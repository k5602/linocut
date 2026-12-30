//! Configuration schema (`linocut.toml`), declarative themes, and SSG scaffolding.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default Open Graph card width in pixels.
pub const DEFAULT_WIDTH: u32 = 1200;
/// Default Open Graph card height in pixels.
pub const DEFAULT_HEIGHT: u32 = 630;

/// Errors raised while loading or decoding a TOML configuration or theme file.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Failed to read the TOML file from disk.
    #[error("failed to read {path}: {source}")]
    Read {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// File contents were not valid TOML for the target schema.
    #[error("failed to parse TOML {path}: {source}")]
    Parse {
        /// Path containing invalid TOML.
        path: PathBuf,
        /// Underlying TOML parser error.
        #[source]
        source: toml::de::Error,
    },
}

/// Top-level `linocut.toml` configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Target directory where generated PNG cards are written.
    #[serde(default = "default_output_dir")]
    pub output_dir: PathBuf,
    /// Card width in pixels (defaults to [`DEFAULT_WIDTH`]).
    #[serde(default = "default_width")]
    pub width: u32,
    /// Card height in pixels (defaults to [`DEFAULT_HEIGHT`]).
    #[serde(default = "default_height")]
    pub height: u32,
    /// Font files or directories loaded explicitly to guarantee deterministic output.
    #[serde(default)]
    pub fonts: Vec<PathBuf>,
    /// Primary CSS `font-family` name used by themed cards.
    #[serde(default = "default_font_family")]
    pub font_family: String,
    /// Remove stale `.png` files in `output_dir` that no longer match any card.
    #[serde(default = "default_prune")]
    pub prune: bool,
    /// Optional path to a standalone TOML theme file.
    pub theme_file: Option<PathBuf>,
    /// Inline declarative theme used when no custom HTML template is configured.
    #[serde(default)]
    pub theme: Theme,
    /// Shared defaults inherited by collections and static cards.
    #[serde(default)]
    pub defaults: Defaults,
    /// Markdown content directories to scan.
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// Explicit one-off cards (for example `site.png` or `about.png`).
    #[serde(default, rename = "static")]
    pub static_cards: Vec<StaticCard>,
}

/// Placement of the accent bar on the card frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentBar {
    /// 4px accent strip along the top edge.
    #[default]
    Top,
    /// 8px accent strip along the left edge.
    Left,
    /// No accent strip.
    None,
}

/// Declarative visual theme compiled directly into a `takumi` node tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// Outer canvas background color.
    pub background: String,
    /// Inner card surface color.
    pub surface: String,
    /// Card and tag border color.
    pub border: String,
    /// Header and footer horizontal rule color.
    pub rule: String,
    /// Primary accent color (accent bar, kicker, tag text).
    pub accent: String,
    /// Secondary accent color (terminal prompt prefix).
    pub accent_alt: String,
    /// Primary title text color.
    pub fg: String,
    /// Muted metadata text color (domain, tagline, handle).
    pub muted: String,
    /// Tag pill background color.
    pub tag_bg: String,
    /// Optional prefix shown before the domain (empty string hides it).
    pub prompt: String,
    /// Inner card corner radius in pixels.
    pub radius: u32,
    /// Outer canvas padding in pixels.
    pub padding: u32,
    /// Accent bar placement.
    pub accent_bar: AccentBar,
    /// Maximum number of tag pills rendered per card.
    pub max_tags: usize,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: "#0d1117".into(),
            surface: "#161b22".into(),
            border: "#30363d".into(),
            rule: "#21262d".into(),
            accent: "#58a6ff".into(),
            accent_alt: "#3fb950".into(),
            fg: "#e6edf3".into(),
            muted: "#8b949e".into(),
            tag_bg: "#21262d".into(),
            prompt: "~$".into(),
            radius: 16,
            padding: 44,
            accent_bar: AccentBar::Top,
            max_tags: 5,
        }
    }
}

impl Theme {
    /// Loads a standalone TOML theme file from disk.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&raw).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Default metadata and optional HTML template shared across all cards.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Defaults {
    /// Optional external HTML/Jinja template path. When omitted, renders from [`Theme`].
    pub template: Option<PathBuf>,
    /// Site domain shown in the header.
    #[serde(default)]
    pub domain: String,
    /// Author or repository handle shown in the footer.
    #[serde(default)]
    pub handle: String,
    /// Short site tagline shown in the footer.
    #[serde(default)]
    pub tagline: String,
    /// Arbitrary extra template variables passed to custom HTML templates.
    #[serde(default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// A Markdown content directory mapped to a set of output cards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collection {
    /// Logical collection name (available as `{collection}` in output patterns).
    pub name: String,
    /// Content directory to scan recursively for `.md` files.
    pub path: PathBuf,
    /// Output filename template supporting `{collection}` and `{slug}`.
    #[serde(default = "default_output_pattern")]
    pub output: String,
    /// Optional per-collection HTML/Jinja template override.
    pub template: Option<PathBuf>,
    /// Optional kicker label override (defaults to `name`).
    pub kicker: Option<String>,
    /// Ordered dotted frontmatter keys tried when resolving the card title.
    #[serde(default = "default_title_fields")]
    pub title_fields: Vec<String>,
    /// Ordered dotted frontmatter keys tried when resolving card tags.
    #[serde(default = "default_tags_fields")]
    pub tags_fields: Vec<String>,
    /// Whether to include `_index.md` section index files.
    #[serde(default)]
    pub include_section_index: bool,
}

/// Explicit standalone card defined directly in `linocut.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticCard {
    /// Output filename inside `output_dir`.
    pub output: String,
    /// Card title text.
    pub title: String,
    /// Optional per-card HTML/Jinja template override.
    pub template: Option<PathBuf>,
    /// Kicker label shown in the top-right header.
    #[serde(default)]
    pub kicker: String,
    /// Tag labels shown as pills.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Optional footer tagline override.
    pub tagline: Option<String>,
    /// Arbitrary extra template variables passed to custom HTML templates.
    #[serde(default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn default_output_dir() -> PathBuf {
    PathBuf::from("static/share")
}

fn default_width() -> u32 {
    DEFAULT_WIDTH
}

fn default_height() -> u32 {
    DEFAULT_HEIGHT
}

fn default_font_family() -> String {
    "JetBrains Mono".into()
}

fn default_prune() -> bool {
    true
}

fn default_output_pattern() -> String {
    "{collection}-{slug}.png".into()
}

fn default_title_fields() -> Vec<String> {
    vec!["extra.share_title".into(), "title".into()]
}

fn default_tags_fields() -> Vec<String> {
    vec!["taxonomies.tags".into(), "tags".into()]
}

impl Config {
    /// Loads and parses a `linocut.toml` configuration file.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&raw).map_err(|source| ConfigError::Parse {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Resolves the active [`Theme`], preferring `theme_file` over inline `[theme]`.
    pub fn resolve_theme(&self, root: &Path) -> Result<Theme, ConfigError> {
        match &self.theme_file {
            Some(path) => Theme::load(&resolve_path(root, path)),
            None => Ok(self.theme.clone()),
        }
    }

    /// Detects the static site generator in `root` and returns `(name, starter_toml)`.
    pub fn scaffold_for_dir(root: &Path) -> (&'static str, String) {
        if root.join("config.toml").exists() && root.join("content").exists() {
            ("zola", zola_scaffold())
        } else if ["hugo.toml", "hugo.yaml", "hugo.json"]
            .iter()
            .any(|f| root.join(f).exists())
        {
            ("hugo", hugo_scaffold())
        } else if ["astro.config.mjs", "astro.config.ts", "astro.config.js"]
            .iter()
            .any(|f| root.join(f).exists())
        {
            ("astro", astro_scaffold())
        } else {
            ("generic", zola_scaffold())
        }
    }
}

/// Resolves `path` relative to `root` unless `path` is already absolute.
pub fn resolve_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn zola_scaffold() -> String {
    r##"output_dir = "static/share"
fonts = ["assets/fonts"]
font_family = "JetBrains Mono"
prune = true

[theme]
background = "#0d1117"
surface = "#161b22"
border = "#30363d"
rule = "#21262d"
accent = "#58a6ff"
accent_alt = "#3fb950"
fg = "#e6edf3"
muted = "#8b949e"
tag_bg = "#21262d"
prompt = "~$"
accent_bar = "top"

[defaults]
domain = "example.com"
handle = "github.com/you"
tagline = "Engineering notes and essays"

[[collections]]
name = "post"
path = "content/blog"
output = "post-{slug}.png"
kicker = "post"
title_fields = ["extra.share_title", "title"]
tags_fields = ["taxonomies.tags", "tags"]

[[static]]
output = "site.png"
kicker = "site"
title = "Engineering notes and essays"
tags = ["systems", "notes"]
"##
    .into()
}

fn hugo_scaffold() -> String {
    r#"output_dir = "static/og"
fonts = ["assets/fonts"]
font_family = "JetBrains Mono"
prune = true

[theme]
accent_bar = "top"

[defaults]
domain = "example.com"
handle = "github.com/you"
tagline = "Engineering notes and essays"

[[collections]]
name = "post"
path = "content/posts"
output = "{slug}.png"
kicker = "post"
title_fields = ["params.share_title", "title"]
tags_fields = ["tags", "categories"]
"#
    .into()
}

fn astro_scaffold() -> String {
    r##"output_dir = "public/og"
fonts = ["src/assets/fonts"]
font_family = "JetBrains Mono"
prune = true

[theme]
background = "#f8f9fa"
surface = "#ffffff"
border = "#e5e7eb"
rule = "#e5e7eb"
accent = "#111827"
accent_alt = "#111827"
fg = "#111827"
muted = "#6b7280"
tag_bg = "#f3f4f6"
prompt = ""
accent_bar = "left"

[defaults]
domain = "example.com"
handle = "github.com/you"
tagline = "Engineering notes and essays"

[[collections]]
name = "post"
path = "src/content/blog"
output = "{slug}.png"
kicker = "post"
title_fields = ["shareTitle", "title"]
tags_fields = ["tags"]
"##
    .into()
}
