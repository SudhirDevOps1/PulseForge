# Contributing to PulseForge

Thank you for contributing to **PulseForge**!

## Development Setup
1. **Rust Toolchain**: Install stable Rust (`rustc` / `cargo` 1.80+).
2. **Node.js**: Install Node.js 20+ and `npm`.
3. **Install UI Dependencies**:
   ```powershell
   cd ui
   npm install --legacy-peer-deps
   ```

## Local Quality Gates (Run Before Every Commit)
```powershell
# 1. Frontend checks
cd ui
npm run typecheck
npm run lint
npm run build
cd ..

# 2. Rust workspace checks
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Release Build
```powershell
cargo build --release -p pulseforge-desktop
```
The stripped, LTO-optimized binary is written to `target/release/pulseforge-desktop.exe`.

## Commit Convention
Use [Conventional Commits](https://www.conventionalcommits.org/):
- `feat:` new feature
- `fix:` bug fix
- `perf:` performance or RAM improvement
- `docs:` documentation updates
- `refactor:` code refactoring without behavior change
- `test:` adding or updating tests
