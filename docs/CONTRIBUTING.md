# Contributing to PulseForge

Thanks for taking the time to contribute to **PulseForge**! This guide covers everything from setup to opening a pull request.

## Development Setup

1. **Rust** 1.80+ (stable) - <https://rustup.rs/>
2. **Node.js** 20+ and **pnpm** - <https://pnpm.io/>
3. **Windows 10/11** with the WebView2 runtime (for the desktop shell)
4. Install UI dependencies:

   ```powershell
   cd ui
   pnpm install
   ```

## Local Quality Gates (Run Before Every Commit)

```powershell
# 1. Frontend checks
cd ui
pnpm typecheck
pnpm lint
pnpm test
pnpm build
cd ..

# 2. Rust workspace checks
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

CI runs the same gates on Windows for every push and pull request.

## Release Build

```powershell
cargo build --release -p pulseforge-desktop
```

The stripped, LTO-optimized binary is written to `target/release/pulseforge-desktop.exe`.

## Project Structure

See [DEVELOPMENT.md](DEVELOPMENT.md) for the crate map and data locations.

## Code Style

- **Rust**: `snake_case`, 4-space indent, `thiserror` at crate boundaries, no `unwrap()` in production paths.
- **TypeScript/React**: functional components, `@/` path alias, Zustand for shared state, 2-space indent.
- Keep comments about *why*, not *what*.
- Every new behavior needs a test: Rust unit test for core/db/tracker logic, Vitest for UI helpers.

## Commit Convention

Use [Conventional Commits](https://www.conventionalcommits.org/):

- `feat:` new feature
- `fix:` bug fix
- `perf:` performance or memory improvement
- `docs:` documentation updates
- `refactor:` code refactoring without behavior change
- `test:` adding or updating tests
- `chore:` tooling, dependencies, CI

## Pull Request Process

1. Fork the repo (or create a branch if you are a member).
2. Keep PRs focused - one logical change per PR.
3. Fill in the PR template, including the commands you ran to verify.
4. Update the relevant `docs/` file when behavior changes.
5. All CI checks must be green before merge.

## Reporting Bugs & Security Issues

- Bugs and feature requests: use the issue templates.
- Security vulnerabilities: **never** a public issue - follow [SECURITY.md](../SECURITY.md).

By participating you agree to the [Code of Conduct](../CODE_OF_CONDUCT.md).
