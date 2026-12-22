# Packaging

Everything here is free to run and nothing publishes by itself. The release workflow (`.github/workflows/release.yml`) fills the templates with the release version and checksums and uploads the results as workflow artifacts, which you review and submit.

| Directory | What it is | Filled in by | Artifact |
| --- | --- | --- | --- |
| `winget/` | winget manifests, `KunalRoyChoudhury.Pith` | `build` job | `winget` |
| `aur/PKGBUILD` | AUR `pith-bin` | `aur` job | `aur` |
| `linux/pith.desktop` | desktop entry for the AppImage, the deb, the AUR package and the tarball | not templated | none |
| `macos/` | `Info.plist.in`, `build-app.sh` (bundle and sign), `install.sh`, and the certificate helpers `make-cert.sh` and `import-cert.sh` | the `macOS package` workflow (`macos-package.yml`) | `pith-macos` |

Every archive and installer carries `LICENSE`, `THIRD-PARTY-NOTICES.md` and `THIRD-PARTY-LICENSES.txt`, the licence texts of the crates in that build, written by `third-party-licenses.py` while packaging. The bare `pith.exe` cannot carry them.

Placeholders are `{{version}}`, `{{sha256}}` and, for winget, `{{date}}`.

## macOS

`macos-package.yml` builds `Pith.app` with `macos/build-app.sh`, starts it, copies `macos/install.sh` to `install-macos.sh`, runs that copy against the zip it just built (install, then `--uninstall`), and uploads `pith-macos-arm64.zip`, `install-macos.sh` and its own `SHA256SUMS` as the `pith-macos` artifact. The `macOS` workflow runs it on every pull request and on master. The release workflow runs it only when the repository variable `PITH_MACOS_RELEASE` is `true`. Then the zip and `install-macos.sh` go into the release `SHA256SUMS`, get a build provenance attestation and are attached to the release, and `release-notes-macos.md` is added at the end of the release body. A failed macOS build stops the release, like any other platform. Once turned on, keep it on: `install-macos.sh` and the install command fetch from the latest release, so a later release without macOS breaks them.

The app is signed ad-hoc. To sign with a self-made certificate instead, make one with `macos/make-cert.sh`, store the `.p12` (base64) and its password as the repository secrets `MACOS_SIGNING_P12` and `MACOS_SIGNING_PASSWORD`, and the release workflow passes those two secrets, and no others, to the package workflow. Pull request runs never get the secrets. A stable identity keeps the same designated requirement across updates, which is what macOS uses to recognise the app; `install-macos.sh` leaves the Accessibility entry alone when the requirement is unchanged and resets it when it changed (ad-hoc builds). See [docs/macos.md](../docs/macos.md). `macos/make-icon.sh` builds `Pith.icns` from `assets/pith.ico` for the bundle. The app is not notarized; see [docs/code-signing.md](../docs/code-signing.md).

## Windows installer and automatic updates (Velopack)

`.github/workflows/velopack-package.yml` turns the release `pith.exe` into a [Velopack](https://velopack.io) package with `vpk pack` (pinned `vpk` version, the same as the `velopack` crate in `Cargo.toml`): `pith-setup.exe`, the full update package `PithApp-<version>-win-full.nupkg`, a delta package when a Velopack release exists before it, and the feed files `releases.win.json` and `assets.win.json`. The release workflow runs it as the `velopack` job; the `Velopack` workflow runs the same file on every pull request that touches packaging or `crates/app`, and by hand, and only uploads the `velopack` artifact (it never publishes). Both install the setup on the runner, check the files, and uninstall it, checking that `%LOCALAPPDATA%\Pith\data` survives.

The pack id is `PithApp` on purpose: Velopack installs into `%LOCALAPPDATA%\<pack id>`, and `%LOCALAPPDATA%\Pith` already holds Pith's own data. Pith checks the GitHub releases of this repository (the newest 10, stable only) for `releases.win.json`, so a release without it, like v0.2.0, is skipped.

The Velopack files go into `SHA256SUMS`, get build attestations and are attached to the GitHub release by the `publish` job, next to the existing files. Nothing existing is renamed: Scoop and winget keep using `pith.exe` and the portable zip.

The AppImage (`pith-x86_64.AppImage`) and the deb (`pith_amd64.deb`) are built by `.github/workflows/linux-package.yml` from the same binary as the tarball. Their names carry no version, so `releases/latest/download/<name>` always fetches the newest one; the version is inside (the deb's control file, the AppImage's binary). The AppImage's `AppRun` is `linux/AppRun`, which adds `--allow-accessibility`. `linux/install.sh` installs the tarball for one user without sudo; CI runs it against the built tarball, including a bad checksum and `--uninstall`. All of them go into `SHA256SUMS`, get a build provenance attestation and are attached to the GitHub release, under the release body, which the `publish` job builds with `.github/scripts/release-body.sh`: the `## [<version>]` section of `CHANGELOG.md`, then `release-notes.md` (the download table), then a link to the full changelog. The job fails when that section or its link reference is missing or empty, and the `CI` workflow runs the same script for the crate version on every pull request.

## winget

Check the release file with Defender and VirusTotal first; winget runs its own scans.

One-time, by hand:

1. Fork `microsoft/winget-pkgs` under your account.
2. Download the `winget` artifact of the release run. Put its three files in `manifests/k/KunalRoyChoudhury/Pith/<version>/` of the fork.
3. Run `winget validate --manifest <dir>` and `winget install --manifest <dir>` on a Windows machine.
4. Open the pull request and wait for it to merge.

After the first version is merged, later releases can be automated with `.github/workflows/winget.yml` (WinGet Releaser). It needs a base version in winget-pkgs to work from, which is why the manual step comes first:

1. Create a classic personal access token with the `public_repo` and `workflow` scopes and save it as the repository secret `WINGET_TOKEN`.
2. Keep the `winget-pkgs` fork under the same account as the repository.
3. Set the repository variable `WINGET_PKGS_SEEDED` to `true`. Until it is set the job is skipped.
4. For each release, run the **WinGet** workflow by hand with the release tag. A release made with the default workflow token does not trigger other workflows, so there is no automatic trigger on purpose.

## Scoop

The repository is its own bucket. Scoop reads manifests from a `bucket/` directory at the repository root when one exists, so `bucket/pith.json` is the live manifest:

```powershell
scoop bucket add pith https://github.com/kunalgoesbyken/pith
scoop install pith
```

`bucket/pith.json` carries `checkver` and `autoupdate` (GitHub releases, hash read from the release `SHA256SUMS`). After each release the `scoop` job of the release workflow sets the version, url and hash from the published `SHA256SUMS` and opens a pull request. That needs **Settings > Actions > General > Allow GitHub Actions to create and approve pull requests**. A pull request made with the workflow token runs no checks, so the job does not merge it: review it and squash-merge it by hand after each release. Running Scoop's `checkver.ps1 -App pith -Dir bucket -Update` in a Scoop checkout gives the same result.

## AUR

`aur/PKGBUILD` builds `pith-bin` from the release tarball and checks its sha256. The release carries the desktop file and the icon inside the tarball, so there is one source and one checksum. Nothing is published automatically.

To publish by hand, with an AUR account and an SSH key:

1. `git clone ssh://aur@aur.archlinux.org/pith-bin.git`
2. Copy the `PKGBUILD` from the `aur` artifact into it.
3. On Arch, run `makepkg --printsrcinfo > .SRCINFO` and `makepkg -si` to test the install.
4. Commit `PKGBUILD` and `.SRCINFO`, then push.
