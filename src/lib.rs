//! Single-binary Open Graph share card generator for static site generators.
//!
//! `linocut` scans Markdown collections (YAML, TOML, or JSON frontmatter),
//! renders deterministic 1200x630 PNG cards via [`takumi`], and skips unchanged
//! outputs by embedding a `blake3` input digest in each PNG's `tEXt` chunk.
//!
//! Default cards are styled from a declarative TOML [`Theme`] compiled directly
//! into a typed `takumi` node tree. For custom layouts, point `template` at an
//! external HTML/Jinja file on disk.
//!
//! The OG motive was my personal devblog
//! but `linocut` is a general-purpose SSG card generator for any Markdown collection.
//!
//! # Example
//!
//! ```no_run
//! use std::path::Path;
//! use linocut::{BuildOptions, Config, build};
//!
//! let config = Config::load(Path::new("linocut.toml"))?;
//! let report = build(Path::new("."), &config, BuildOptions::default())?;
//! println!("rendered {} card(s) in {}ms", report.rendered, report.elapsed_ms);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![warn(missing_docs)]

/// PNG `tEXt` chunk hashing and incremental cache helpers.
pub mod cache;
/// TOML configuration, declarative themes, and SSG scaffolding.
pub mod config;
/// YAML, TOML, and JSON frontmatter parser with SSG slug resolution.
pub mod frontmatter;
/// Parallel planning, rendering, atomic writes, and stale output pruning.
pub mod pipeline;
/// Card rendering trait and `takumi` backend.
pub mod render;

pub use config::{AccentBar, Config, ConfigError, Theme};
pub use pipeline::{BuildError, BuildOptions, BuildReport, build};
pub use render::{CardFields, CardSource, RenderError, Renderer, TakumiRenderer};
