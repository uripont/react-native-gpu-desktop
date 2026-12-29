# Contributing

This proof of concept is no longer in active development. Issues and pull requests may get a slow reply or none at all. Forks are welcome. Bug reports still help others if you describe what broke, name the OS and GPU, and include a screenshot or log.

## Before you start

Read the [project scope](docs/scope.md). Keep React Native's Fabric core unmodified. Host changes belong in the C++ shim in `package/fabric` or the Rust crate in `package/shell`. For anything larger than a fix, open an issue first to agree on the approach.

## Check your change

On macOS, install the [prerequisites](docs/getting-started.md) and run these commands from a fresh clone. The acceptance log must include an `ALL PASS` line.

```sh
npm run setup
npm test
npm run lint
npm run test:acceptance
```

See [Development](docs/development.md) for Linux container checks and Windows setup and tests. Windows needs manual checks because [CI](docs/development.md#continuous-integration) has no Windows job.

## Code conventions

- Use `cargo fmt` with the default configuration and run clippy with `-D warnings`.
- Explain each `unsafe` block with a `// SAFETY:` comment. Clippy enforces this with `clippy::undocumented_unsafe_blocks`.
- Log through the `log` crate. Reserve `println!` for CLI output or lines that scripts parse.
- Return recoverable errors instead of panicking.

## Pull requests

- Keep each pull request to one change. Explain what changed and why.
- List the OS and GPU you tested on. If the change affects Linux or Windows, say whether you built it there.
- For rendering changes, attach before and after images from `--screenshot`, which uses the window's paint path.
- For performance claims, include numbers from the [benchmark runner](bench/README.md).

By opening a pull request you agree to license your contribution under the project's [MIT license](LICENSE). Add notices for third-party code or assets to [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Conduct

Be kind and assume good faith. Maintainers may remove comments or contributions that harass or demean others.
