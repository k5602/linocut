# Custom HTML / Jinja Templates

When declarative `[theme]` styling is not enough, point `template` in `[defaults]`, a `[[collections]]` entry, or a `[[static]]` card at an external `.html` file on disk.

```toml
[defaults]
template = "templates/og-card.html"
```

Templates are rendered with [MiniJinja](https://docs.rs/minijinja) and parsed into a layout tree with `takumi::from_html`.

## Context variables

Every template receives these variables:

| Variable | Type | Description |
| :--- | :--- | :--- |
| `title` | string | Resolved card title. |
| `kicker` | string | Collection or static card kicker label. |
| `tags` | array of strings | Resolved tag list. |
| `domain` | string | Value from `defaults.domain`. |
| `handle` | string | Value from `defaults.handle`. |
| `tagline` | string | Card or default tagline. |
| `font_family` | string | Value from top-level `font_family`. |
| `width` | integer | Canvas width in pixels. |
| `height` | integer | Canvas height in pixels. |
| `meta` | object (collections only) | Complete parsed frontmatter map for the Markdown file (for example `meta.date` or `meta.extra.author`). |
| `<extra>` | any JSON value | Keys from `defaults.extra` (and `static.extra` for static cards) are merged at top level. |

## Built-in Jinja filters

- `spaced_upper`: uppercases a string and inserts spaces between characters (`"post"` -> `"P O S T"`).
- `title_size`: returns a recommended pixel font size (`62`, `54`, `46`, `40`, or `36`) based on character count.
- `truncate_chars(n)`: truncates text to at most `n` characters, appending `" ..."` when trimmed.

## Minimal template example

```html
<div style="width:{{ width }}px;height:{{ height }}px;background:#0d1117;padding:48px;display:flex;font-family:'{{ font_family }}';box-sizing:border-box;">
  <div style="flex:1;background:#161b22;border:2px solid #30363d;border-radius:16px;padding:36px 44px;display:flex;flex-direction:column;justify-content:space-between;box-sizing:border-box;">
    <div style="display:flex;justify-content:space-between;color:#8b949e;font-size:22px;">
      <span>{{ domain }}</span>
      <span style="color:#58a6ff;">{{ kicker | spaced_upper }}</span>
    </div>
    <div style="color:#e6edf3;font-size:{{ title | title_size }}px;font-weight:800;line-height:1.25;">
      {{ title }}
    </div>
    <div style="display:flex;justify-content:space-between;color:#8b949e;font-size:22px;">
      <span>{{ tagline | truncate_chars(48) }}</span>
      <span>{{ handle }}</span>
    </div>
  </div>
</div>
```

## Caching behavior

The raw template file contents and serialized JSON context are included in the `blake3` input hash. Editing the template file automatically invalidates only the cards that use it.
