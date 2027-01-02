# Releases

Speechify ships on three channels.

| Channel | Comes from | Version | GitHub release |
| --- | --- | --- | --- |
| Stable | `release/X.Y` | the `Cargo.toml` version, `X.Y.Z` | `vX.Y.Z`, the first time that version lands on the branch |
| Nightly | every push to `main` | `<Cargo.toml version>-nightly.<run>` | a prerelease, `v0.1.0-nightly.57` |
| Preview | a branch you pick by hand | `<Cargo.toml version>-preview.<run>` | a prerelease, `v0.1.0-preview.58`, titled with the branch |

The workspace `version` in the root `Cargo.toml` is the only place a version is written. CI adds the suffix and passes the result to Tauri (`--config {"version": …}`) and to the binary (`SPEECHIFY_VERSION`), so the window footer, `speechify --version`, the installer names, the `VERSION` file and the release title all agree. Every release carries `SHA256SUMS`. The run number keeps versions unique and sortable even when a branch name has slashes in it.

Pull requests build all three installers and keep them as workflow artifacts for a week, but publish nothing and never see the signing secrets. A push or a manual run runs the CI tests too, and publishes only if they pass. Every run is its own group, so one nightly or preview never cancels another.

Publishing is safe to rerun. The release is created as a draft with every file attached and only then made public. A rerun skips a version that is already published, rebuilds an unfinished draft of the same commit, and stops if the tag or draft belongs to another commit. A tag is never moved and a published file is never replaced.

## Publish a preview

1. Push the branch to this repository. Only preview code you trust: the branch's own workflow runs with the signing secrets, and it must already contain preview support.
2. Open [Actions → Release](https://github.com/Sumedhbhat/speechify/actions/workflows/release.yml), click **Run workflow**, pick the branch under **Use workflow from**, and click the green **Run workflow** button. A manual run always makes a preview, even on `main` or a release branch.
3. When the run finishes, **Speechify <version> — Preview of <branch>** is on the [releases page](https://github.com/Sumedhbhat/speechify/releases), and its notes name the commit. Each run makes a new, permanent preview.

## Install or change channels

For a first install, download the Linux `.deb`, the macOS `.dmg` or the Windows `-installer.exe` from the release. The `.app.tar.gz`, the `.sig` files and `update.json` are for the updater.

Open **Settings → Updates**. It shows the installed version and its channel, and **Update channel** starts on that channel. Choosing another channel saves it and does not contact GitHub.

- **Stable** offers GitHub's latest release. **Nightly** offers the newest signed nightly. Click **Check for updates**.
- **Preview** lists every signed preview with its branch, version and date. Click **Browse previews**, and **Load older previews** for more.

Pick a release and click **Download <version>**. The updater fetches that release's `update.json`, downloads the installer for this system and checks its signature. Then click **Install <version> and restart**. This works for an older version too, so it is also how you go back. Finish dictating first: the button waits while you dictate. On Linux, installing runs `dpkg` and asks for an administrator password. Speechify never checks or installs anything in the background. Releases from before the updater existed must be installed by hand.

## Updater signatures

The publish job signs the Linux and Windows installers and an archive of the already code-signed macOS app with the project's Tauri CLI. Each signature also covers the version it was made for. The release's `update.json` lists the download address and signature for each system. The app asks for the exact version you picked, and the updater refuses an installer whose signature doesn't match the public key in `apps/speechify/tauri.conf.json` or names another version (`requireSignedVersion`). A checksum alone never authorizes an update.

The encrypted private key and its password are the Actions secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, with a separate backup kept by the maintainer. This key belongs to Speechify only; Speechify Effect has its own. Replacing it strands every installed copy unless an update signed with the old key first ships the new public key.

## Cutting a stable release

1. Check that `Cargo.toml` on `main` says `X.Y.0`.
2. `git switch -c release/X.Y main && git push -u origin release/X.Y`. CI publishes `vX.Y.0`.
3. Open a pull request on `main` that bumps `Cargo.toml` to `X.(Y+1).0`.

A fix for a released line goes into a pull request against `release/X.Y` that also bumps the patch version. A push that leaves the version unchanged builds but doesn't publish.

## Signing

- **macOS**: `apps/speechify/scripts/package-macos.sh` signs the app with the certificate in the `MACOS_CERTIFICATE_P12` secret, then builds the disk image. A stable identity matters because macOS ties Accessibility and microphone permission to it: an ad hoc signature would make every user grant them again after each update. Releases refuse to build without the certificate; pull requests sign ad hoc. The app is signed with the hardened runtime, which notarization will need. The certificate is self-signed and the app is not notarized, so on first launch macOS blocks it: open System Settings → Privacy & Security and choose Open Anyway.
- **Windows**: not signed yet. SmartScreen warns on first run. `speechify --version` prints only when its output is redirected, because the app is a GUI program without a console.
- **Linux**: the updater checks the detached signature of the `.deb`. For a manual download, check it against `SHA256SUMS`.

## Why not Alchemy

[Alchemy](https://github.com/alchemy-run/alchemy) was evaluated on 2026-12-15 for releases and signing. Its second version is written in Effect and still in beta. Its GitHub package can manage repository secrets, variables, environments and rulesets, and a `Release` resource that creates the release record, but nothing uploads release assets, and no resource builds, signs, notarizes or produces updater manifests. Those steps are exactly what this workflow does, so Alchemy would add a beta dependency without removing any of them. A declarative `Release` resource would also delete the release when its stack is torn down, which goes against never removing a published release.

## Later

- Windows signing through `bundle.windows.signCommand`, and Developer ID notarization on macOS.
- `dpkg` sorts a nightly or preview after the stable release of the same number. The updater installs the chosen `.deb` directly with `dpkg -i`, so that only matters for an apt repository, which would need Debian's `~` separator.
- Pruning old nightly releases.
