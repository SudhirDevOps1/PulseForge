# Releasing PulseForge

## Versioning Policy (SemVer)

PulseForge follows [Semantic Versioning](https://semver.org/) with the standard **0.x pre-release rules**: while the major version is `0`, anything may change.

| Change | Version bump | Example |
| --- | --- | --- |
| Breaking change (API, storage, behavior) | MINOR | `0.1.0` -> `0.2.0` |
| New feature (backwards compatible) | MINOR | `0.1.0` -> `0.2.0` |
| Bug fix / docs / perf | PATCH | `0.1.0` -> `0.1.1` |
| First stable API | MAJOR | `0.x` -> `1.0.0` |

Tags are always `v`-prefixed (`v0.1.0`) and match the manifest version exactly - the Release workflow refuses to publish otherwise.

## Single Source of Truth

The version lives in four places that must never drift:

| File | Field |
| --- | --- |
| `Cargo.toml` | `[workspace.package] version` |
| `src-tauri/tauri.conf.json` | `version` |
| `ui/package.json` | `version` |
| `ui/src/config/version.ts` | `APP_VERSION` + `APP_RELEASE_DATE` |

Never edit them by hand. Use the bump script:

```powershell
# Preview
.\scripts\bump-version.ps1 -Version 0.2.0 -WhatIf

# Apply
.\scripts\bump-version.ps1 -Version 0.2.0
```

`Cargo.lock` refreshes on the next `cargo` command.

## Branching Model

- `main` is always releasable.
- Work happens on short-lived branches (`feat/...`, `fix/...`, `docs/...`) merged through pull requests.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `perf:`, `docs:`, `refactor:`, `test:`, `chore:`.

## Release Checklist

1. **Green main** - the latest CI run on `main` passes.
2. **Changelog** - move the `Unreleased` entries in `CHANGELOG.md` into a new `## [x.y.z] - YYYY-MM-DD` section and update the comparison links.
3. **Bump the version** - `.\scripts\bump-version.ps1 -Version x.y.z`.
4. **Docs** - update any version references in `README.md` / `docs/`.
5. **Quality gates**:
   ```powershell
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cd ui; pnpm typecheck; pnpm lint; pnpm test; pnpm build; cd ..
   ```
6. **Commit**:
   ```powershell
   git add -A
   git commit -m "chore(release): vx.y.z"
   ```
7. **Tag and push**:
   ```powershell
   git tag vx.y.z
   git push origin main --tags
   ```
8. **Release workflow** - `.github/workflows/release.yml` builds the UI, compiles the release binary, packages the NSIS installer and publishes the GitHub Release with generated notes.
9. **Verify** - download `PulseForge_x.y.z_x64-setup.exe` from the release page and smoke-test it on a clean Windows install.

## Hotfixes

Branch from the release tag, apply the fix, bump PATCH, and run the same checklist:

```powershell
git switch -c fix/crash-on-export v0.1.0
# ... fix ...
.\scripts\bump-version.ps1 -Version 0.1.1
git commit -am "fix: crash on export"
git tag v0.1.1
git push origin fix/crash-on-export --tags
```

## Release Artifacts

- `PulseForge_<version>_x64-setup.exe` - NSIS installer (per-user, no admin required).
- Release binaries are **not code-signed yet**, so Windows SmartScreen may warn on first run. Code signing is tracked as a follow-up in [AUDIT_AND_PLAN.md](AUDIT_AND_PLAN.md).
