# Contributing to HomePulse

Thank you for contributing! Please follow these SDLC standards before opening a pull request:

1. **Branching**: Create a feature or fix branch from `main` (e.g., `feat/air-quality-provider`).
2. **Code Formatting**: Run `cargo fmt --all` and ensure `cargo fmt --all -- --check` passes.
3. **Static Analysis**: Run `cargo clippy --all-targets -- -D warnings` with zero warnings.
4. **Testing**: Add unit and/or integration tests (`wiremock`) for new providers or behaviors, and run `cargo test`.
5. **Documentation**: Update `docs/API.md` and `CHANGELOG.md` for user-facing changes.
6. **Security**: Never commit `.env` files, credentials, or `unsafe` Rust code.
