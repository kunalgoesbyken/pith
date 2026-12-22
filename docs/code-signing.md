# Code signing policy

## Where things stand

**Pith's releases are not code-signed.** `pith.exe`, the installer `pith-setup.exe`, its update packages, the Linux files and the macOS app have no certificate from a certificate authority, which is why Windows may show "Windows protected your PC".

I applied to the [SignPath Foundation](https://signpath.org/) for its free code signing for open-source projects. It turned the application down on 2026-12-09. I will apply again when the project is older. Nothing on this page, in the README or on the website is signed by SignPath, and no signing provider backs Pith today.

Instead, every release file is built by GitHub Actions from a version tag of this repository and gets a build attestation. Check a download with the attestation and the checksum, as [docs/verify.md](verify.md) describes. That tells you which commit of this repository built the file. An update downloaded by the installer copy is checked against the SHA-256 in the release's `releases.win.json`, not by a signature.

## What each platform gets

- **Windows.** Unsigned: `pith.exe`, the portable zip, `pith-setup.exe` and the update packages. Click **More info**, then **Run anyway** when SmartScreen asks. Smart App Control, when it is on, blocks unsigned programs; [docs/verify.md](verify.md) says what to do then.
- **Linux.** The tarball, AppImage and deb are unsigned and carry a GitHub build attestation.
- **macOS.** The app is built and tested by CI. Its zip and `install-macos.sh` are attached to a release, attested and listed in `SHA256SUMS` once the maintainer turns macOS releases on. The app is signed ad-hoc, or with a self-made certificate when the maintainer has stored one as a repository secret. It is not signed by Apple and not notarized. `install-macos.sh` (`packaging/macos/install.sh` in this repository) checks the download against `SHA256SUMS`, then clears the quarantine flag, so macOS does not run its own Gatekeeper check on it, and it says so when it runs. Because an ad-hoc signature has no stable identity, macOS sees every update as a different app: `install-macos.sh` clears the old Accessibility entry so macOS asks again, and Pith tells you when it finds a stale one (see [macos.md](macos.md)).

## How it is built

- Releases are built by GitHub Actions, from a version tag of this repository, by the workflow [`.github/workflows/release.yml`](../.github/workflows/release.yml) on a GitHub-hosted Windows runner. It runs the tests, then `cargo build --locked --release`, with the dependency versions pinned by `Cargo.lock` and the workflow actions pinned by commit.
- Nobody builds a release on their own PC, and no binary is uploaded by hand.
- The build records a GitHub build attestation for every release file, and the workflow verifies each one before it publishes.
- The file properties of `pith.exe` name the product `Pith`, and the version comes from the version in `Cargo.toml`, which the release workflow checks against the tag.

## Who

Pith has one maintainer, [Kunal Roy Choudhury](https://github.com/kunalgoesbyken), who writes the code, reviews changes from other people before they are merged, and starts each release. The GitHub account of the maintainer has multi-factor authentication on.

## Privacy

Pith does not send what you type anywhere. The only things it contacts, and only these, are the model download and the update check (when you click it, when Pith starts and once a day, unless you switch it off; the installer copy also downloads the update from github.com). Both are described in [docs/privacy.md](privacy.md), and [docs/verify.md](verify.md) shows how to check them on your own PC. There is no telemetry, no account and no crash report.

## Installing and removing

Pith has an optional installer, `pith-setup.exe`, and it also runs as a single exe with no install. [docs/uninstall.md](uninstall.md) lists everything it writes and how to remove it. On each start it adds a Start menu shortcut, and it adds a start-at-login entry only if you turn on Start with Windows in Settings. Both are listed in the uninstall page.

## Problems

If you think a release file is not what this page says, report it privately as described in [SECURITY.md](../SECURITY.md).
