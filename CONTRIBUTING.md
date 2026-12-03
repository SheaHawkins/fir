# Contributing to fir

## Toolchain

Rust is pinned to **1.100** in `rust-toolchain.toml`; `rustup` installs it automatically.

## Formatting and style

- Format with `cargo fmt`. Config lives in `rustfmt.toml` (stable options only, 100-column width).
- Lint with `cargo clippy --all-targets -- -D warnings`. Lints are configured under `[lints]` in
  `Cargo.toml` (`clippy::pedantic` on, `unsafe_code` forbidden, `unwrap()` discouraged).
- Prefer `Result` and `?` over `unwrap`/`expect` outside tests.
- Every public item gets a doc comment; modules start with a `//!` summary.
- Editor settings (LF, UTF-8, 4-space indent) come from `.editorconfig`.

CI fails on any formatting diff or clippy warning.

Dependencies are checked with [cargo-deny](https://embarkstudios.github.io/cargo-deny/)
(`cargo deny check`, configured in `deny.toml`): no known security advisories, and only
permissive licenses compatible with MIT.

## Commits

Commit messages must follow [Conventional Commits](https://www.conventionalcommits.org/),
enforced by [Cocogitto](https://docs.cocogitto.io/). After cloning, install the hook:

```sh
cog install-hook --all
```

## Supported platforms

CI builds and tests on Linux, Windows and macOS, each on x86_64 and aarch64.
