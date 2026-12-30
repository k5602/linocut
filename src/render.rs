//! Card rendering abstraction and `takumi` backend.
//! replacable via the `Renderer` trait so we aren't married to takumi

use std::fs;
use std::path::{Path, PathBuf};

use minijinja::Environment;
use serde::Serialize;
use serde_json::Value;
use takumi::prelude::{
    FontResource, Fonts, FromHtmlOptions, Node, OutputFormat, RenderOptions, Style,
    StyleDeclarationBlock, Viewport,
};
use takumi::{render, write_image};
use thiserror::Error;
use walkdir::WalkDir;

use crate::config::{AccentBar, Theme, resolve_path};

/// Errors raised while loading fonts, evaluating templates, or rasterizing cards.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Failed to read a font file from disk.
    #[error("failed to read font {path}: {source}")]
    FontRead {
        /// Path to the font file.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// `takumi` rejected the font binary.
    #[error("failed to register font {path}: {message}")]
    FontRegister {
        /// Path to the rejected font file.
        path: PathBuf,
        /// Font parser error message.
        message: String,
    },
    /// Failed to read an external HTML/Jinja template file.
    #[error("failed to read template {path}: {source}")]
    TemplateRead {
        /// Path to the template file.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// MiniJinja failed to parse or render an external HTML template.
    #[error("template render failed: {0}")]
    Template(#[from] minijinja::Error),
    /// `takumi::from_html` failed to parse rendered HTML.
    #[error("HTML parse failed: {0}")]
    Html(String),
    /// Rasterization or PNG encoding failed.
    #[error("image render failed: {0}")]
    Render(String),
}

/// Normalized metadata passed to the themed node builder or HTML template context.
#[derive(Debug, Clone, Serialize)]
pub struct CardFields {
    /// Card headline.
    pub title: String,
    /// Short section label rendered in the header.
    pub kicker: String,
    /// Tag labels rendered as pills.
    pub tags: Vec<String>,
    /// Site domain shown in the header.
    pub domain: String,
    /// Author or repository handle shown in the footer.
    pub handle: String,
    /// Footer tagline text.
    pub tagline: String,
    /// Primary CSS `font-family` name.
    pub font_family: String,
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
}

/// Input specification for a single card render.
#[derive(Debug, Clone)]
pub enum CardSource {
    /// Declarative TOML theme rendered directly into a typed `takumi` node tree.
    ///
    /// Boxed to keep enum size balanced with `HtmlTemplate`.
    Themed {
        /// Resolved card fields.
        card: Box<CardFields>,
        /// Visual theme tokens.
        theme: Box<Theme>,
    },
    /// External HTML/Jinja template file rendered via MiniJinja and `takumi::from_html`.
    HtmlTemplate {
        /// Raw template source loaded from disk.
        source: String,
        /// JSON context exposed to Jinja expressions.
        ctx: Value,
    },
}

/// Backend interface for rasterizing a [`CardSource`] into PNG bytes.
pub trait Renderer: Sync {
    /// Renders one card and returns raw PNG bytes (without `linocut:hash` chunk).
    fn render_png(&self, source: &CardSource) -> Result<Vec<u8>, RenderError>;
}

/// `takumi`-backed renderer with preloaded explicit fonts.
pub struct TakumiRenderer {
    fonts: Fonts,
    width: u32,
    height: u32,
    font_fingerprint: String,
}

impl TakumiRenderer {
    /// Loads all fonts under `font_paths` and builds a reusable renderer.
    ///
    /// System fonts are intentionally never loaded so local and CI builds stay
    /// byte-deterministic across operating systems.
    pub fn new(
        root: &Path,
        font_paths: &[PathBuf],
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        let mut files = collect_font_files(root, font_paths);
        files.sort();

        let (fonts, hasher) = files.into_iter().try_fold(
            (Fonts::default(), blake3::Hasher::new()),
            |(mut fonts, mut hasher), path| {
                let bytes = fs::read(&path).map_err(|source| RenderError::FontRead {
                    path: path.clone(),
                    source,
                })?;
                hasher.update(&bytes);
                fonts.register(FontResource::new(bytes)).map_err(|err| {
                    RenderError::FontRegister {
                        path,
                        message: err.to_string(),
                    }
                })?;
                Ok::<_, RenderError>((fonts, hasher))
            },
        )?;

        Ok(Self {
            fonts,
            width,
            height,
            font_fingerprint: hasher.finalize().to_hex().to_string(),
        })
    }

    /// Returns the `blake3` hex digest of all loaded font files for cache invalidation.
    pub fn font_fingerprint(&self) -> &str {
        &self.font_fingerprint
    }

    fn rasterize(&self, node: Node) -> Result<Vec<u8>, RenderError> {
        let options = RenderOptions::builder()
            .viewport(Viewport::new((self.width, self.height)))
            .node(node)
            .fonts(&self.fonts)
            .build();

        let image = render(options).map_err(|err| RenderError::Render(err.to_string()))?;
        let mut png = Vec::new();
        write_image(&image, &mut png, OutputFormat::Png)
            .map_err(|err| RenderError::Render(err.to_string()))?;
        Ok(png)
    }
}

impl Renderer for TakumiRenderer {
    fn render_png(&self, source: &CardSource) -> Result<Vec<u8>, RenderError> {
        let node = match source {
            CardSource::Themed { card, theme } => build_themed_node(card, theme),
            CardSource::HtmlTemplate { source, ctx } => {
                let html = render_jinja(source, ctx)?;
                takumi::from_html(&html, FromHtmlOptions::default())
                    .map_err(|err| RenderError::Html(err.to_string()))?
            }
        };
        self.rasterize(node)
    }
}

/// Reads an external HTML/Jinja template file relative to `root`.
pub fn load_template_file(root: &Path, path: &Path) -> Result<String, RenderError> {
    let resolved = resolve_path(root, path);
    fs::read_to_string(&resolved).map_err(|source| RenderError::TemplateRead {
        path: resolved,
        source,
    })
}

fn css(declarations: &str) -> Style {
    Style::from(StyleDeclarationBlock::parse_loosy(declarations))
}

fn build_themed_node(card: &CardFields, theme: &Theme) -> Node {
    let accent_border = match theme.accent_bar {
        AccentBar::Top => format!("border-top:4px solid {};", theme.accent),
        AccentBar::Left => format!("border-left:8px solid {};", theme.accent),
        AccentBar::None => String::new(),
    };

    let brand_items: Vec<Node> = [
        (!theme.prompt.is_empty()).then(|| {
            Node::text(theme.prompt.clone()).with_style(css(&format!(
                "color:{};font-size:30px;font-weight:800;",
                theme.accent_alt
            )))
        }),
        (!card.domain.is_empty()).then(|| {
            Node::text(card.domain.clone()).with_style(css(&format!(
                "color:{};font-size:24px;font-weight:400;",
                theme.muted
            )))
        }),
    ]
    .into_iter()
    .flatten()
    .collect();

    let header = Node::container([
        Node::container(brand_items).with_style(css("display:flex;align-items:center;gap:14px;")),
        Node::text(spaced_upper(&card.kicker)).with_style(css(&format!(
            "color:{};font-size:22px;font-weight:400;",
            theme.accent
        ))),
    ])
    .with_style(css(&format!(
        "display:flex;justify-content:space-between;align-items:center;border-bottom:2px solid {};padding-bottom:18px;",
        theme.rule
    )));

    let title_node = Node::text(card.title.clone()).with_style(css(&format!(
        "color:{};font-size:{}px;font-weight:800;line-height:1.25;",
        theme.fg,
        title_size(&card.title)
    )));

    let tag_pills: Vec<Node> = card
        .tags
        .iter()
        .take(theme.max_tags)
        .map(|tag| {
            Node::container([Node::text(format!("#{tag}")).with_style(css(&format!(
                "color:{};font-size:22px;font-weight:400;",
                theme.accent
            )))])
            .with_style(css(&format!(
                "background:{};border:1px solid {};border-radius:6px;padding:6px 12px;display:flex;",
                theme.tag_bg, theme.border
            )))
        })
        .collect();

    let body_children: Vec<Node> = std::iter::once(title_node)
        .chain((!tag_pills.is_empty()).then(|| {
            Node::container(tag_pills).with_style(css("display:flex;flex-wrap:wrap;gap:12px;"))
        }))
        .collect();

    let body = Node::container(body_children).with_style(css(
        "display:flex;flex-direction:column;justify-content:center;flex:1;gap:28px;padding:16px 0;",
    ));

    let footer = Node::container([
        Node::text(truncate_chars(&card.tagline, 48)).with_style(css(&format!(
            "color:{};font-size:22px;font-weight:400;",
            theme.muted
        ))),
        Node::text(card.handle.clone()).with_style(css(&format!(
            "color:{};font-size:22px;font-weight:400;",
            theme.muted
        ))),
    ])
    .with_style(css(&format!(
        "display:flex;justify-content:space-between;align-items:center;border-top:2px solid {};padding-top:18px;",
        theme.rule
    )));

    let frame = Node::container([header, body, footer]).with_style(css(&format!(
        "flex:1;background:{};border:2px solid {};{}border-radius:{}px;padding:28px 44px;display:flex;flex-direction:column;justify-content:space-between;box-sizing:border-box;",
        theme.surface, theme.border, accent_border, theme.radius
    )));

    Node::container([frame]).with_style(css(&format!(
        "width:{}px;height:{}px;background:{};padding:{}px;display:flex;font-family:'{}';box-sizing:border-box;",
        card.width, card.height, theme.background, theme.padding, card.font_family
    )))
}

fn render_jinja(template_source: &str, ctx: &Value) -> Result<String, minijinja::Error> {
    let mut env = Environment::new();
    env.add_filter("spaced_upper", |s: String| spaced_upper(&s));
    env.add_filter("title_size", |s: String| title_size(&s));
    env.add_filter("truncate_chars", |s: String, n: usize| {
        truncate_chars(&s, n)
    });
    env.add_template("card", template_source)?;
    env.get_template("card")?.render(json_to_jinja(ctx))
}

fn collect_font_files(root: &Path, entries: &[PathBuf]) -> Vec<PathBuf> {
    entries
        .iter()
        .map(|entry| resolve_path(root, entry))
        .flat_map(|full| {
            if full.is_file() {
                vec![full]
            } else if full.is_dir() {
                WalkDir::new(full)
                    .into_iter()
                    .filter_map(Result::ok)
                    .map(|e| e.into_path())
                    .filter(|p| p.is_file())
                    .collect()
            } else {
                Vec::new()
            }
        })
        .filter(|p| is_font(p))
        .collect()
}

fn is_font(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|ext| matches!(ext.as_str(), "ttf" | "otf" | "woff" | "woff2"))
}

fn json_to_jinja(val: &Value) -> minijinja::Value {
    match val {
        Value::Null => minijinja::Value::from(()),
        Value::Bool(b) => minijinja::Value::from(*b),
        Value::Number(n) => n
            .as_i64()
            .map(minijinja::Value::from)
            .or_else(|| n.as_u64().map(minijinja::Value::from))
            .unwrap_or_else(|| minijinja::Value::from(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => minijinja::Value::from(s.as_str()),
        Value::Array(items) => items.iter().map(json_to_jinja).collect(),
        Value::Object(map) => {
            minijinja::Value::from_pairs(map.iter().map(|(k, v)| (k.as_str(), json_to_jinja(v))))
        }
    }
}

fn spaced_upper(val: &str) -> String {
    val.to_uppercase()
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_size(title: &str) -> i64 {
    match title.chars().count() {
        0..=22 => 62,
        23..=36 => 54,
        37..=54 => 46,
        55..=74 => 40,
        _ => 36,
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let prefix: String = text.chars().take(max_chars.saturating_sub(4)).collect();
    format!("{} ...", prefix.trim_end())
}
