# Configuration Specification (`linocut.toml`)

All relative paths in `linocut.toml` are resolved relative to the directory containing the config file.

## Top-level fields

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `output_dir` | string (path) | `"static/share"` | Directory where generated `.png` files are written. |
| `width` | integer (`u32`) | `1200` | Card width in pixels. |
| `height` | integer (`u32`) | `630` | Card height in pixels. |
| `fonts` | array of paths | `[]` | Font files or directories scanned recursively for `.ttf`, `.otf`, `.woff`, `.woff2`. System fonts are never loaded. |
| `font_family` | string | `"JetBrains Mono"` | Primary CSS `font-family` applied to themed cards and passed to templates. |
| `prune` | boolean | `true` | Delete `.png` files in `output_dir` that do not match any planned card. |
| `theme_file` | string (path, optional) | unset | Path to a standalone TOML theme file. Overrides inline `[theme]`. |
| `theme` | table | see [themes.md](themes.md) | Inline declarative visual theme used when no HTML template is configured. |

## `[defaults]`

Shared defaults inherited by all `[[collections]]` and `[[static]]` entries.

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `template` | string (path, optional) | unset | External HTML/Jinja template file. When omitted, cards render from `[theme]` / `theme_file`. |
| `domain` | string | `""` | Domain label shown in the card header. |
| `handle` | string | `""` | Handle or repository URL shown in the card footer. |
| `tagline` | string | `""` | Short site tagline shown in the card footer. |
| `extra` | table | `{}` | Arbitrary key-value pairs merged into custom HTML template contexts. |

## `[[collections]]`

Each `[[collections]]` entry scans a directory recursively for `.md` files and emits one card per document.

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `name` | string | required | Logical name available as `{collection}` in `output` and default `kicker`. |
| `path` | string (path) | required | Directory containing Markdown files. Missing directories are skipped. |
| `output` | string | `"{collection}-{slug}.png"` | Output filename pattern inside `output_dir`. Supports `{collection}` and `{slug}`. |
| `template` | string (path, optional) | inherits `defaults.template` | Per-collection HTML/Jinja template override. |
| `kicker` | string (optional) | `name` | Header kicker label. |
| `title_fields` | array of strings | `["extra.share_title", "title"]` | Dotted frontmatter keys checked in order for the card title. Falls back to `slug`. |
| `tags_fields` | array of strings | `["taxonomies.tags", "tags"]` | Dotted frontmatter keys checked in order for tag pills. |
| `include_section_index` | boolean | `false` | When `false`, `_index.md` files are skipped. |

## `[[static]]`

Defines explicit standalone cards (such as `site.png` or `about.png`) not backed by a Markdown file.

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `output` | string | required | Output filename inside `output_dir`. |
| `title` | string | required | Card title text. |
| `template` | string (path, optional) | inherits `defaults.template` | Per-card HTML/Jinja template override. |
| `kicker` | string | `""` | Header kicker label. |
| `tags` | array of strings | `[]` | Tag labels rendered as pills. |
| `tagline` | string (optional) | inherits `defaults.tagline` | Footer tagline override. |
| `extra` | table | `{}` | Extra template variables (overrides `defaults.extra` keys). |

## Frontmatter & slug resolution

`linocut` strips UTF-8 BOMs, normalizes CRLF to LF, and parses three frontmatter formats:

1. **TOML**: delimited by full-line `+++` fences.
2. **YAML**: delimited by full-line `---` fences.
3. **JSON**: leading `{ ... }` JSON object at the top of the file.

Documents with `draft = true` (or `draft: true`) are skipped unless `--include-drafts` is passed.

Slugs resolve in this order:

1. Non-empty `slug` field in frontmatter.
2. Parent directory name when the file is a leaf bundle named `index.md` (for example `content/blog/my-post/index.md` -> `my-post`).
3. File stem, with any leading Jekyll date prefix (`YYYY-MM-DD-`) stripped.

Duplicate output filenames across `[[static]]` and `[[collections]]` fail the build with an error before any files are written.

## CLI reference

```text
linocut init   [-o, --output <PATH>] [-f, --force]
linocut build  [-c, --config <PATH>] [-f, --force] [--check] [--include-drafts] [--json]
```

- `--force`: bypass PNG `tEXt` hash checks and re-render all cards.
- `--check`: do not write or delete files; exit `0` if every expected card is up to date and no extra `.png` files exist, or exit `1` listing stale/missing/extra files.
- `--include-drafts`: include documents with `draft = true`.
- `--json`: print the `BuildReport` struct as JSON to stdout.
