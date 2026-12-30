//! Markdown frontmatter extraction for YAML (`---`), TOML (`+++`), and JSON (`{...}`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use thiserror::Error;

/// Errors raised while reading or decoding Markdown frontmatter.
#[derive(Debug, Error)]
pub enum FrontmatterError {
    /// Failed to read the Markdown source file from disk.
    #[error("failed to read {path}: {source}")]
    Read {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Frontmatter block was malformed for its detected format.
    #[error("failed to parse {format} frontmatter in {path}: {message}")]
    Parse {
        /// Path containing the invalid frontmatter.
        path: PathBuf,
        /// Detected format (`TOML`, `YAML`, or `JSON`).
        format: &'static str,
        /// Parser diagnostic message.
        message: String,
    },
}

/// Parsed frontmatter metadata and resolved slug for one Markdown file.
#[derive(Debug, Clone)]
pub struct Document {
    /// Source file path.
    pub path: PathBuf,
    /// Resolved URL/output slug.
    pub slug: String,
    /// Whether the document is marked `draft = true`.
    pub draft: bool,
    /// Raw frontmatter key-value map.
    pub data: Map<String, Value>,
}

/// Reads and parses frontmatter from a Markdown file on disk.
pub fn parse_file(path: &Path) -> Result<Document, FrontmatterError> {
    fs::read_to_string(path)
        .map_err(|source| FrontmatterError::Read {
            path: path.to_path_buf(),
            source,
        })
        .and_then(|raw| parse_str(path, &raw))
}

/// Parses frontmatter from an in-memory Markdown string.
pub fn parse_str(path: &Path, raw: &str) -> Result<Document, FrontmatterError> {
    // Strip UTF-8 BOM and normalize CRLF so delimiter matching stays uniform across different OSes.
    // microsoft is the problem not the spec: https://spec.commonmark.org/0.30/#unicode-byte-order-mark
    let normalized = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(raw)
        .replace("\r\n", "\n");
    let data = extract_map(path, &normalized)?;
    let slug = resolve_slug(path, &data);
    let draft = data.get("draft").and_then(Value::as_bool).unwrap_or(false);

    Ok(Document {
        path: path.to_path_buf(),
        slug,
        draft,
        data,
    })
}

fn extract_map(path: &Path, text: &str) -> Result<Map<String, Value>, FrontmatterError> {
    let to_obj = |v: Value| v.as_object().cloned().unwrap_or_default();

    if let Some(block) = delimited_block(text, "+++") {
        return toml::from_str::<Value>(block)
            .map(to_obj)
            .map_err(|err| FrontmatterError::Parse {
                path: path.to_path_buf(),
                format: "TOML",
                message: err.to_string(),
            });
    }

    if let Some(block) = delimited_block(text, "---") {
        return serde_yaml_ng::from_str::<Value>(block)
            .map(to_obj)
            .map_err(|err| FrontmatterError::Parse {
                path: path.to_path_buf(),
                format: "YAML",
                message: err.to_string(),
            });
    }

    if text.starts_with('{')
        && let Some(first) = serde_json::Deserializer::from_str(text)
            .into_iter::<Value>()
            .next()
    {
        return first.map(to_obj).map_err(|err| FrontmatterError::Parse {
            path: path.to_path_buf(),
            format: "JSON",
            message: err.to_string(),
        });
    }

    Ok(Map::new())
}

// Match full-line delimiters rather than substring search so `---` horizontal rules
// or indented YAML literals cannot prematurely terminate the block.
fn delimited_block<'a>(text: &'a str, fence: &str) -> Option<&'a str> {
    let (first, rest) = text.split_once('\n')?;
    (first.trim_end() == fence).then_some(())?;

    rest.split('\n')
        .scan(0usize, |offset, line| {
            let start = *offset;
            *offset += line.len() + 1;
            Some((start, line))
        })
        .find(|(_, line)| line.trim_end() == fence)
        .map(|(end, _)| &rest[..end])
}

/// Resolves a dotted key path (such as `"extra.share_title"`) inside a JSON object map.
pub fn lookup<'a>(map: &'a Map<String, Value>, dotted: &str) -> Option<&'a Value> {
    let mut parts = dotted.split('.');
    let first = map.get(parts.next()?)?;
    parts.try_fold(first, |cur, part| cur.as_object()?.get(part))
}

/// Returns the first non-empty string found across candidate dotted field paths.
pub fn lookup_string(map: &Map<String, Value>, fields: &[String]) -> Option<String> {
    fields.iter().find_map(|field| {
        lookup(map, field)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

/// Returns the first non-empty list of strings found across candidate dotted field paths.
pub fn lookup_string_list(map: &Map<String, Value>, fields: &[String]) -> Vec<String> {
    fields
        .iter()
        .find_map(|field| {
            let items: Vec<String> = lookup(map, field)?
                .as_array()?
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect();
            (!items.is_empty()).then_some(items)
        })
        .unwrap_or_default()
}

fn resolve_slug(path: &Path, map: &Map<String, Value>) -> String {
    if let Some(slug) = map
        .get("slug")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return slug.to_owned();
    }

    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("card");

    // Leaf page bundles (e.g. content/blog/my-post/index.md) inherit the parent directory name.
    let raw = if stem == "index" {
        path.parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
    } else {
        stem
    };

    strip_jekyll_date(raw).to_owned()
}

fn strip_jekyll_date(stem: &str) -> &str {
    match stem.as_bytes() {
        [y0, y1, y2, y3, b'-', m0, m1, b'-', d0, d1, b'-', rest @ ..]
            if !rest.is_empty()
                && [y0, y1, y2, y3, m0, m1, d0, d1]
                    .iter()
                    .all(|b| b.is_ascii_digit()) =>
        {
            &stem[11..]
        }
        _ => stem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toml_and_nested_fields() {
        let doc = parse_str(
            Path::new("content/blog/hello.md"),
            "+++\ntitle = \"Hello\"\nslug = \"custom\"\n[taxonomies]\ntags = [\"rust\", \"ssg\"]\n[extra]\nshare_title = \"Short Hello\"\n+++\nbody\n",
        )
        .unwrap();

        assert_eq!(doc.slug, "custom");
        assert!(!doc.draft);
        assert_eq!(
            lookup_string(&doc.data, &["extra.share_title".into(), "title".into()]).as_deref(),
            Some("Short Hello")
        );
        assert_eq!(
            lookup_string_list(&doc.data, &["taxonomies.tags".into()]),
            vec!["rust", "ssg"]
        );
    }

    #[test]
    fn parses_yaml_with_bom_and_crlf() {
        let doc = parse_str(
            Path::new("content/blog/2026-03-10-win-napi.md"),
            "\u{feff}---\r\ntitle: \"Windows: N-API\"\r\ndraft: true\r\ntags:\r\n  - windows\r\n  - rust\r\n---\r\nbody",
        )
        .unwrap();

        assert_eq!(doc.slug, "win-napi");
        assert!(doc.draft);
        assert_eq!(
            lookup_string(&doc.data, &["title".into()]).as_deref(),
            Some("Windows: N-API")
        );
        assert_eq!(
            lookup_string_list(&doc.data, &["tags".into()]),
            vec!["windows", "rust"]
        );
    }

    #[test]
    fn resolves_leaf_bundle_slug_from_parent() {
        let doc = parse_str(
            Path::new("content/blog/my-bundle/index.md"),
            "---\ntitle: Bundle\n---\n",
        )
        .unwrap();
        assert_eq!(doc.slug, "my-bundle");
    }
}
