<p align="center">
  <img src="assets/logo.svg" alt="linocut" width="480" />
</p>

<p align="center">
  Single-binary Open Graph share card generator for static site generators.
</p>

---

`linocut` scans Markdown collections (YAML, TOML, or JSON frontmatter), renders deterministic 1200x630 PNG cards with [`takumi`](https://crates.io/crates/takumi), and skips unchanged outputs by embedding a `blake3` input digest inside each PNG's `tEXt` chunk.

Zero Python, zero Node, zero headless browser.

## Why linocut

- **Declarative TOML themes, zero HTML baked in**: style cards via `[theme]` in `linocut.toml` or a standalone `theme_file`. `linocut` compiles themes directly into a typed `takumi` node tree with no HTML parsing overhead. Drop down to an external `.html` Jinja template only when you need a custom layout.
- **Zero-sidecar incremental cache**: every PNG stores a `linocut:hash` `tEXt` chunk right after `IHDR` (byte offset 33). Warm builds verify freshness by reading the first ~128 bytes without decoding pixels or maintaining a `.cache` file.
- **Cross-OS determinism**: system fonts are never loaded. Point `fonts` at vendored `.ttf`/`.otf`/`.woff`/`.woff2` files so local builds and CI produce identical output.
- **SSG-native defaults**: handles Zola (`+++`, `extra.*`, `taxonomies.tags`, `_index.md`), Hugo (`params.*`, leaf bundles `slug/index.md`), Astro, 11ty, and Jekyll (`YYYY-MM-DD-slug.md`).
- **Fast**: on a 7-card site (1200x630 PNGs, parallel via `rayon`), cold builds take ~25 ms, warm builds ~2 ms, and `--check` ~2 ms. Stripped release binary is ~8.9 MB.

## Quick start

```bash
# Install from source
cargo install --path .

# Detect Zola / Hugo / Astro and scaffold linocut.toml
linocut init

# Generate cards (incremental, parallel, prunes stale PNGs)
linocut build

# Verify cards are up to date in CI without modifying files
linocut build --check
```

## Example `linocut.toml`

```toml
output_dir = "static/share"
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
```

## Library usage

`linocut` also exposes its pipeline as a Rust crate:

```rust
use std::path::Path;
use linocut::{BuildOptions, Config, build};

let config = Config::load(Path::new("linocut.toml"))?;
let report = build(Path::new("."), &config, BuildOptions::default())?;
println!("rendered {} card(s) in {}ms", report.rendered, report.elapsed_ms);
```

## Documentation

- [Configuration specification (`linocut.toml`)](docs/config.md)
- [Theme specification (`[theme]` and `theme_file`)](docs/themes.md)
- [Custom HTML/Jinja templates](docs/templates.md)
- [Contributing](CONTRIBUTING.md)

## Disclosure

LLMs has been used on tests hardening , some micro optimizations and Assets/Documentation of this project. 

## License

Licensed under the [BSD-3-Clause](Cargo.toml) license.
