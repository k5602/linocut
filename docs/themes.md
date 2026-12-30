# Theme Specification (`[theme]` and `theme_file`)

When no external HTML `template` is set, `linocut` compiles the active `Theme` directly into a typed `takumi` node tree.

Themes can be defined inline under `[theme]` in `linocut.toml`, or stored in a standalone `.toml` file referenced via `theme_file = "path/to/theme.toml"`. When `theme_file` is set, it takes precedence over inline `[theme]`.

## Fields

All fields are optional; omitted fields fall back to the defaults below.

| Field | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `background` | CSS color | `"#0d1117"` | Outer canvas background color. |
| `surface` | CSS color | `"#161b22"` | Inner card surface color. |
| `border` | CSS color | `"#30363d"` | Card frame and tag pill border color. |
| `rule` | CSS color | `"#21262d"` | Header and footer divider rule color. |
| `accent` | CSS color | `"#58a6ff"` | Accent bar, kicker text, and tag text color. |
| `accent_alt` | CSS color | `"#3fb950"` | Prompt prefix text color. |
| `fg` | CSS color | `"#e6edf3"` | Main title text color. |
| `muted` | CSS color | `"#8b949e"` | Domain, tagline, and handle text color. |
| `tag_bg` | CSS color | `"#21262d"` | Tag pill background color. |
| `prompt` | string | `"~$"` | Prefix before `domain`. Set to `""` to hide it. |
| `radius` | integer (`u32`) | `16` | Inner card corner radius in pixels. |
| `padding` | integer (`u32`) | `44` | Outer canvas padding around the card frame in pixels. |
| `accent_bar` | enum string | `"top"` | Accent strip placement: `"top"` (4px top border), `"left"` (8px left border), or `"none"`. |
| `max_tags` | integer (`usize`) | `5` | Maximum number of tag pills rendered per card. |

## Example standalone theme files

### Terminal dark (`themes/terminal.toml`)

```toml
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
radius = 16
padding = 44
accent_bar = "top"
max_tags = 5
```

### Editorial light (`themes/paper.toml`)

```toml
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
radius = 12
padding = 56
accent_bar = "left"
max_tags = 5
```

Use it from `linocut.toml`:

```toml
theme_file = "themes/paper.toml"
```
