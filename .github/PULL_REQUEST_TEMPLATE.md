## Summary

<!-- What does this PR change and why? Link related issues with "Closes #123". -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Performance / memory improvement
- [ ] Refactor (no behavior change)
- [ ] Documentation
- [ ] Tests / CI

## How was it verified?

<!-- Paste the commands you ran and their outcome. -->

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
# cd ui; pnpm typecheck; pnpm lint; pnpm test; pnpm build
```

## Checklist

- [ ] Tests added/updated for the change (or explained why not)
- [ ] `cargo clippy` and the UI lint pass with zero warnings
- [ ] Docs in `docs/` updated when behavior changed
- [ ] No secrets, personal data or generated artifacts committed
- [ ] Commits follow Conventional Commits
