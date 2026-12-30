# AGENTS.md

## Verification

Run before finishing any change:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

## Non-negotiable constraints

- **MSRV `1.91` (`takumi = "=2.23.2"`)**: do not upgrade `takumi` (`2.25.0` requires `rustc 1.101`) without explicit approval to raise MSRV.
- **No embedded HTML templates**: do not bake `.html` templates into the binary via `include_str!`. Default layouts must compile from declarative TOML (`Theme`) into `takumi` nodes; HTML templates are external user files only.
- **Explicit fonts only**: never enable system font discovery. Builds must stay deterministic across OSes.
- **PNG cache chunk layout**: `linocut:hash` `tEXt` chunk must stay spliced immediately after `IHDR` (offset 33, before `IDAT`) because `read_png_hash` stops scanning at `IDAT`.
- **Public API docs**: `#![warn(missing_docs)]` is enforced; document every new public item and module.
- **Tests**: only add tests that guard real invariants or regressions. No `unwrap()`/`expect()` outside tests.
