# Contributing to linocut

`linocut` aims to stay small, fast, and deterministic. Prefer minimal changes that keep the binary self-contained and the public API narrow.

## Requirements

- Rust `1.95` or newer (edition 2024).
- A C compiler for `libwebp-sys` (pulled in statically by `takumi-raster`).

## Dependency & MSRV policy

- `takumi` is intentionally pinned to `=2.23.2` to preserve the `1.95` MSRV (`takumi-core 0.40.1` declares `1.91` but uses `1.95` `if let` guards; `takumi 2.24+` requires `rustc 1.101`). Do not bump it without an explicit MSRV decision.
- Do not add system-font auto-discovery, fonts must remain explicitly configured so builds stay deterministic across macOS, Linux, and Windows.
- Do not embed HTML templates into the binary. Visual defaults belong in declarative TOML (`Theme`) compiled directly into `takumi` nodes.

## Verification before opening a PR

Run all checks locally and ensure zero warnings:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo build --release
```

## Code style

- Avoid `unwrap()` and `expect()` outside tests.
- Document every public item with `///` and every module with `//!` (`#![warn(missing_docs)]` is enabled).
- Keep comments focused on *why* an invariant exists, not *what* the code does.
- Only add tests that guard real invariants or regressions.

## License

By contributing, you agree that your contributions will be licensed under the BSD-3-Clause license.
