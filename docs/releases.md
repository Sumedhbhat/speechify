# Releases

Speechify ships on two channels, following the same rules as every other project here.

| Channel | Comes from | Version | GitHub release |
| --- | --- | --- | --- |
| Nightly | every push to `main` | `<Cargo.toml version>-nightly.<run>` | a prerelease, `v0.1.0-nightly.57` |
| Stable | `release/X.Y` | the `Cargo.toml` version, `X.Y.Z` | `vX.Y.Z`, the first time that version lands on the branch |

The workspace `version` in the root `Cargo.toml` is the only place a version is written. CI adds the nightly suffix and passes the result to Tauri (`--config {"version": …}`) and to the binary (`SPEECHIFY_VERSION`), so the window footer, `speechify --version`, the installer names, the `VERSION` file and the release title all agree. Every release carries `SHA256SUMS`.

Pull requests build all three installers and keep them as workflow artifacts for a week, but publish nothing.

## Cutting a stable release

1. Check that `Cargo.toml` on `main` says `X.Y.0`.
2. `git switch -c release/X.Y main && git push -u origin release/X.Y`. CI publishes `vX.Y.0`.
3. Open a pull request on `main` that bumps `Cargo.toml` to `X.(Y+1).0`.

A fix for a released line goes into a pull request against `release/X.Y` that also bumps the patch version. A push that leaves the version unchanged builds but doesn't publish.

## Signing

- **macOS**: `apps/speechify/scripts/package-macos.sh` signs the app with the certificate in the `MACOS_CERTIFICATE_P12` secret, then builds the disk image. A stable identity matters because macOS ties Accessibility and microphone permission to it: an ad hoc signature would make every user grant them again after each update. Releases refuse to build without the certificate; pull requests sign ad hoc. The certificate is self-signed, so the app is not notarized and Gatekeeper asks the user to open it once.
- **Windows**: not signed yet. SmartScreen warns on first run.
- **Linux**: the `.deb` is not signed; its checksum is in `SHA256SUMS`.

## Why not Alchemy

[Alchemy](https://github.com/alchemy-run/alchemy) was evaluated on 2026-12-15 for releases and signing. Its second version is written in Effect and still in beta. Its GitHub package can manage repository secrets, variables, environments and rulesets, and a `Release` resource that creates the release record, but nothing uploads release assets, and no resource builds, signs, notarizes or produces updater manifests. Those steps are exactly what this workflow does, so Alchemy would add a beta dependency without removing any of them.

Where it could help later is the repository around the release: keeping the signing secrets (for example from 1Password), the `main` ruleset and its required checks, and an update bucket in code. That is worth revisiting when the updater arrives, because the update feed needs a stable place to live.
