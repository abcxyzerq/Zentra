# Contributing to Zentra

Thank you for considering a contribution to Zentra. Whether you fix a bug, improve chart rendering, or update documentation, your help is appreciated.

The most important rule is simple: **one pull request does one thing.**

## Code of conduct

Be respectful and constructive. Critique the code rather than the person, and keep discussions focused on making Zentra better.

## How to contribute

### Report a bug

Open an issue on [GitHub Issues](https://github.com/abcxyzerq/Zentra/issues). Before you do, search existing issues to avoid duplicates. A useful report includes:

- What you expected and what happened instead.
- Steps to reproduce the issue (screenshots or short recordings help).
- Your environment: Zentra version, Windows version, GPU, and MetaTrader 5 build if the bridge is involved.

### Request a feature

Open an issue on [GitHub Issues](https://github.com/abcxyzerq/Zentra/issues) to discuss the idea before writing a large change.

## Pull request guidelines

- Keep each PR focused on a single bug fix, feature, refactor, or documentation update.
- If a feature needs a refactor first, land the refactor in its own PR before opening the feature PR.
- Add or update tests in `native/` for any behavior change.
- Update documentation (`README.md`, `native/docs/`, or `desktop/docs/`) if your change affects user-facing behavior.
- Review your own diff for leftover debug output or unrelated changes.

### PR process

1. Fork the repository and create a descriptive branch from `main`:
   ```sh
   git checkout -b fix/crosshair-label-clipping
   ```
2. Make your changes in `native/`.
3. Run the Rust workspace tests from `native/`:
   ```sh
   cargo test --workspace
   cargo run --release -p zentra-app -- --demo
   ```
4. Commit with clear, English messages and open a pull request against `main`.

## Code style

- Write all code, comments, commit messages, and documentation in English.
- Keep comments focused on *why* rather than *what*.
- Match the surrounding Rust idioms and crate boundaries inside `native/crates/`.
- Do not name other charting products in code, comments, commit messages, or docs.

## License

Zentra is licensed under the **Apache License 2.0** (see [LICENSE](LICENSE)). By contributing, you agree that your contributions will be licensed under the same license.
