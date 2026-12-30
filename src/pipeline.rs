//! Parallel card planning, incremental rendering, atomic writes, and stale pruning.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value};
use thiserror::Error;
use walkdir::WalkDir;

use crate::cache;
use crate::config::{Config, ConfigError, Theme, resolve_path};
use crate::frontmatter::{self, FrontmatterError};
use crate::render::{
    CardFields, CardSource, RenderError, Renderer, TakumiRenderer, load_template_file,
};

/// Errors raised during a [`build`] run.
#[derive(Debug, Error)]
pub enum BuildError {
    /// Failed to load the configured theme file.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// Failed to parse frontmatter in a Markdown file.
    #[error(transparent)]
    Frontmatter(#[from] FrontmatterError),
    /// Failed to render a card image.
    #[error(transparent)]
    Render(#[from] RenderError),
    /// Filesystem I/O failure while creating directories, writing PNGs, or pruning.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Two cards resolved to the same output filename.
    #[error("duplicate output target {0}")]
    DuplicateOutput(String),
}

/// Runtime flags controlling a [`build`] invocation.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuildOptions {
    /// Ignore cached PNG `tEXt` hashes and re-render every card.
    pub force: bool,
    /// Dry-run drift verification: report stale/missing/extra files without mutating disk.
    pub check: bool,
    /// Include Markdown documents marked `draft = true`.
    pub include_drafts: bool,
}

/// Summary produced by [`build`] and [`build_with_renderer`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct BuildReport {
    /// Number of cards rendered and written.
    pub rendered: usize,
    /// Number of cards skipped because their PNG `tEXt` hash matched.
    pub skipped: usize,
    /// Number of stale PNGs deleted from `output_dir`.
    pub pruned: usize,
    /// Filenames that are missing or stale (populated in `--check` mode).
    pub stale: Vec<String>,
    /// Unexpected `.png` filenames in `output_dir` (populated in `--check` mode).
    pub extra: Vec<String>,
    /// Total wall-clock duration in milliseconds.
    pub elapsed_ms: u64,
}

impl BuildReport {
    /// Returns `true` when `--check` found no missing, stale, or extra files.
    pub fn is_clean(&self) -> bool {
        self.stale.is_empty() && self.extra.is_empty()
    }
}

struct CardJob {
    filename: String,
    output_path: PathBuf,
    source: CardSource,
    hash: String,
}

enum JobOutcome {
    Rendered,
    Skipped,
    Stale(String),
}

/// Builds all configured cards using the default [`TakumiRenderer`].
pub fn build(root: &Path, config: &Config, opts: BuildOptions) -> Result<BuildReport, BuildError> {
    let start = Instant::now();
    let renderer = TakumiRenderer::new(root, &config.fonts, config.width, config.height)?;
    build_with_renderer(
        root,
        config,
        opts,
        &renderer,
        renderer.font_fingerprint(),
        start,
    )
}

/// Builds all configured cards using a custom [`Renderer`] implementation.
pub fn build_with_renderer(
    root: &Path,
    config: &Config,
    opts: BuildOptions,
    renderer: &dyn Renderer,
    font_fingerprint: &str,
    start: Instant,
) -> Result<BuildReport, BuildError> {
    let theme = config.resolve_theme(root)?;
    let output_dir = resolve_path(root, &config.output_dir);
    let jobs = plan_jobs(
        root,
        config,
        &theme,
        &output_dir,
        font_fingerprint,
        opts.include_drafts,
    )?;

    if !opts.check {
        fs::create_dir_all(&output_dir).map_err(|source| BuildError::Io {
            path: output_dir.clone(),
            source,
        })?;
    }

    let expected: BTreeSet<&str> = jobs.iter().map(|j| j.filename.as_str()).collect();

    let mut report = jobs
        .par_iter()
        .map(|job| run_job(job, renderer, opts))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .fold(BuildReport::default(), |mut acc, outcome| {
            match outcome {
                JobOutcome::Rendered => acc.rendered += 1,
                JobOutcome::Skipped => acc.skipped += 1,
                JobOutcome::Stale(name) => acc.stale.push(name),
            }
            acc
        });

    report.stale.sort();

    if config.prune && output_dir.exists() {
        let extras = find_extra_pngs(&output_dir, &expected)?;
        if opts.check {
            report.extra = extras.into_iter().map(|(name, _)| name).collect();
        } else {
            report.pruned = extras.iter().try_fold(0usize, |count, (_, path)| {
                fs::remove_file(path)
                    .map(|()| count + 1)
                    .map_err(|source| BuildError::Io {
                        path: path.clone(),
                        source,
                    })
            })?;
        }
    }

    report.elapsed_ms = start.elapsed().as_millis() as u64;
    Ok(report)
}

fn run_job(
    job: &CardJob,
    renderer: &dyn Renderer,
    opts: BuildOptions,
) -> Result<JobOutcome, BuildError> {
    let up_to_date =
        !opts.force && cache::read_png_hash(&job.output_path).as_deref() == Some(job.hash.as_str());

    if up_to_date {
        return Ok(JobOutcome::Skipped);
    }

    if opts.check {
        return Ok(JobOutcome::Stale(job.filename.clone()));
    }

    let raw_png = renderer.render_png(&job.source)?;
    let tagged = cache::embed_png_hash(&raw_png, &job.hash);
    atomic_write(&job.output_path, &tagged)?;
    Ok(JobOutcome::Rendered)
}

fn plan_jobs(
    root: &Path,
    config: &Config,
    theme: &Theme,
    output_dir: &Path,
    font_fingerprint: &str,
    include_drafts: bool,
) -> Result<Vec<CardJob>, BuildError> {
    let theme_bytes = serde_json::to_vec(theme).unwrap_or_default();
    let dims = format!("{}x{}:{}", config.width, config.height, config.font_family);
    let mut template_cache: BTreeMap<PathBuf, String> = BTreeMap::new();

    let static_jobs = config
        .static_cards
        .iter()
        .map(|card| {
            let fields = CardFields {
                title: card.title.clone(),
                kicker: card.kicker.clone(),
                tags: card.tags.clone(),
                domain: config.defaults.domain.clone(),
                handle: config.defaults.handle.clone(),
                tagline: card
                    .tagline
                    .clone()
                    .unwrap_or_else(|| config.defaults.tagline.clone()),
                font_family: config.font_family.clone(),
                width: config.width,
                height: config.height,
            };
            let template_path = card
                .template
                .as_deref()
                .or(config.defaults.template.as_deref());
            let extra = config
                .defaults
                .extra
                .iter()
                .chain(card.extra.iter())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();

            make_job(
                root,
                output_dir,
                card.output.clone(),
                fields,
                theme,
                &theme_bytes,
                template_path,
                extra,
                None,
                &dims,
                font_fingerprint,
                &mut template_cache,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    let collection_jobs = config
        .collections
        .iter()
        .filter_map(|coll| {
            let dir = resolve_path(root, &coll.path);
            dir.exists().then_some((coll, dir))
        })
        .try_fold(Vec::new(), |mut acc, (coll, dir)| {
            let mut md_files: Vec<PathBuf> = WalkDir::new(dir)
                .into_iter()
                .filter_map(Result::ok)
                .map(|e| e.into_path())
                .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md"))
                .filter(|p| {
                    coll.include_section_index
                        || p.file_name().and_then(|n| n.to_str()) != Some("_index.md")
                })
                .collect();
            md_files.sort();

            let template_path = coll
                .template
                .as_deref()
                .or(config.defaults.template.as_deref());
            for path in md_files {
                let doc = frontmatter::parse_file(&path)?;
                if doc.draft && !include_drafts {
                    continue;
                }
                let title = frontmatter::lookup_string(&doc.data, &coll.title_fields)
                    .unwrap_or_else(|| doc.slug.clone());
                let tags = frontmatter::lookup_string_list(&doc.data, &coll.tags_fields);
                let filename = coll
                    .output
                    .replace("{collection}", &coll.name)
                    .replace("{slug}", &doc.slug);

                let fields = CardFields {
                    title,
                    kicker: coll.kicker.clone().unwrap_or_else(|| coll.name.clone()),
                    tags,
                    domain: config.defaults.domain.clone(),
                    handle: config.defaults.handle.clone(),
                    tagline: config.defaults.tagline.clone(),
                    font_family: config.font_family.clone(),
                    width: config.width,
                    height: config.height,
                };

                acc.push(make_job(
                    root,
                    output_dir,
                    filename,
                    fields,
                    theme,
                    &theme_bytes,
                    template_path,
                    config.defaults.extra.clone(),
                    Some(doc.data),
                    &dims,
                    font_fingerprint,
                    &mut template_cache,
                )?);
            }
            Ok::<_, BuildError>(acc)
        })?;

    let all: Vec<CardJob> = static_jobs.into_iter().chain(collection_jobs).collect();
    let mut seen = BTreeSet::new();
    all.iter().try_for_each(|job| {
        seen.insert(job.filename.as_str())
            .then_some(())
            .ok_or_else(|| BuildError::DuplicateOutput(job.filename.clone()))
    })?;

    Ok(all)
}

#[allow(clippy::too_many_arguments)]
fn make_job(
    root: &Path,
    output_dir: &Path,
    filename: String,
    fields: CardFields,
    theme: &Theme,
    theme_bytes: &[u8],
    template_path: Option<&Path>,
    extra: BTreeMap<String, Value>,
    meta: Option<Map<String, Value>>,
    dims: &str,
    font_fingerprint: &str,
    template_cache: &mut BTreeMap<PathBuf, String>,
) -> Result<CardJob, BuildError> {
    let (source, hash) = match template_path {
        Some(path) => {
            let tmpl_src = load_cached_template(root, path, template_cache)?;
            let mut ctx = serde_json::to_value(&fields)
                .ok()
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            ctx.extend(extra);
            if let Some(m) = meta {
                ctx.insert("meta".into(), Value::Object(m));
            }
            let ctx_val = Value::Object(ctx);
            let ctx_bytes = serde_json::to_vec(&ctx_val).unwrap_or_default();
            let hash = cache::input_hash(&[
                b"html",
                dims.as_bytes(),
                font_fingerprint.as_bytes(),
                tmpl_src.as_bytes(),
                &ctx_bytes,
            ]);
            (
                CardSource::HtmlTemplate {
                    source: tmpl_src,
                    ctx: ctx_val,
                },
                hash,
            )
        }
        None => {
            let fields_bytes = serde_json::to_vec(&fields).unwrap_or_default();
            let hash = cache::input_hash(&[
                b"themed",
                dims.as_bytes(),
                font_fingerprint.as_bytes(),
                theme_bytes,
                &fields_bytes,
            ]);
            (
                CardSource::Themed {
                    card: Box::new(fields),
                    theme: Box::new(theme.clone()),
                },
                hash,
            )
        }
    };

    Ok(CardJob {
        output_path: output_dir.join(&filename),
        filename,
        source,
        hash,
    })
}

fn load_cached_template(
    root: &Path,
    path: &Path,
    cache: &mut BTreeMap<PathBuf, String>,
) -> Result<String, RenderError> {
    if let Some(existing) = cache.get(path) {
        return Ok(existing.clone());
    }
    let src = load_template_file(root, path)?;
    cache.insert(path.to_path_buf(), src.clone());
    Ok(src)
}

fn find_extra_pngs(
    output_dir: &Path,
    expected: &BTreeSet<&str>,
) -> Result<Vec<(String, PathBuf)>, BuildError> {
    let mut extras: Vec<(String, PathBuf)> = fs::read_dir(output_dir)
        .map_err(|source| BuildError::Io {
            path: output_dir.to_path_buf(),
            source,
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| BuildError::Io {
            path: output_dir.to_path_buf(),
            source,
        })?
        .into_iter()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_owned();
            (!expected.contains(name.as_str())).then_some((name, p))
        })
        .collect();
    extras.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(extras)
}

// Write to a sibling temp file and rename so interrupted or concurrent builds
// never leave half-written PNGs in `output_dir`.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), BuildError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| BuildError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let tmp = path.with_extension("png.tmp");
    fs::write(&tmp, bytes).map_err(|source| BuildError::Io {
        path: tmp.clone(),
        source,
    })?;
    fs::rename(&tmp, path).map_err(|source| BuildError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct StubRenderer {
        calls: AtomicUsize,
    }

    impl Renderer for StubRenderer {
        fn render_png(&self, _source: &CardSource) -> Result<Vec<u8>, RenderError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let mut buf = Vec::new();
            buf.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
            buf.extend_from_slice(&13u32.to_be_bytes());
            buf.extend_from_slice(b"IHDR");
            buf.extend_from_slice(&[0u8; 13]);
            buf.extend_from_slice(&0u32.to_be_bytes());
            buf.extend_from_slice(&0u32.to_be_bytes());
            buf.extend_from_slice(b"IEND");
            buf.extend_from_slice(&0u32.to_be_bytes());
            Ok(buf)
        }
    }

    #[test]
    fn incremental_build_skips_unchanged_and_prunes_stale() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("content/blog")).unwrap();
        fs::write(
            root.join("content/blog/first.md"),
            "---\ntitle: First Post\ntags: [rust]\n---\n",
        )
        .unwrap();
        fs::write(
            root.join("content/blog/_index.md"),
            "---\ntitle: Blog\n---\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("static/share")).unwrap();
        fs::write(root.join("static/share/old-card.png"), b"stale").unwrap();

        let cfg: Config = toml::from_str(
            r#"
output_dir = "static/share"
prune = true
[[collections]]
name = "post"
path = "content/blog"
output = "post-{slug}.png"
"#,
        )
        .unwrap();

        let stub = StubRenderer {
            calls: AtomicUsize::new(0),
        };

        let first = build_with_renderer(
            root,
            &cfg,
            BuildOptions::default(),
            &stub,
            "fp",
            Instant::now(),
        )
        .unwrap();
        assert_eq!(first.rendered, 1);
        assert_eq!(first.skipped, 0);
        assert_eq!(first.pruned, 1);
        assert!(!root.join("static/share/old-card.png").exists());

        let second = build_with_renderer(
            root,
            &cfg,
            BuildOptions::default(),
            &stub,
            "fp",
            Instant::now(),
        )
        .unwrap();
        assert_eq!(second.rendered, 0);
        assert_eq!(second.skipped, 1);
        assert_eq!(second.pruned, 0);
        assert_eq!(stub.calls.load(Ordering::SeqCst), 1);

        let check = build_with_renderer(
            root,
            &cfg,
            BuildOptions {
                check: true,
                ..Default::default()
            },
            &stub,
            "fp",
            Instant::now(),
        )
        .unwrap();
        assert!(check.is_clean());
    }
}
