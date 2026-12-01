# Code signing policy

## Where things stand

**Pith's releases are not code-signed yet.** `pith.exe` has no signing certificate, which is why Windows may show "Windows protected your PC". I am applying to the [SignPath Foundation](https://signpath.org/) for its free code signing for open-source projects. It may be turned down for a project this young. If it is, I will say so here and apply again later.

Until a release is signed, check it with the build attestation and the checksum, as [docs/verify.md](verify.md) describes. That tells you which commit of this repository built the file.

This page is the policy that will apply once signing starts. Everything below that says "will" is not true yet.

## What will be signed

Only the Windows program `pith.exe`, built from this repository: <https://github.com/kunalgoesbyken/pith>. The exe inside the portable zip is the same file, and so is the one inside the installer `pith-setup.exe` and its update packages. When signing starts, the installer, the updater (`Update.exe`) and `pith.exe` are signed in the same release workflow, through `vpk pack --signTemplate`. Until then the installer and the updater are as unsigned as `pith.exe`, and an update is checked against the SHA-256 in the release's `releases.win.json`, not by a signature. Nothing is signed that was not built from this source. The Linux tarball is not part of this and is not signed by SignPath; it only carries a GitHub build attestation.

## How it is built

- Releases are built by GitHub Actions, from a version tag of this repository, by the workflow [`.github/workflows/release.yml`](../.github/workflows/release.yml) on a GitHub-hosted Windows runner. It runs the tests, then `cargo build --locked --release`, with the dependency versions pinned by `Cargo.lock` and the workflow actions pinned by commit.
- Nobody builds a release on their own PC, and no binary is uploaded by hand.
- The build already records a GitHub build attestation for every release file. Signing will be added to that same workflow, so the signature will confirm a valid, automated build of this source.
- The file properties of `pith.exe` name the product `Pith`, and the version comes from the version in `Cargo.toml`, which the release workflow checks against the tag.

## Team and roles

Pith has one maintainer, so one person holds every role.

| Role | Who |
|---|---|
| Authors (may change the source without another review) | [Kunal Roy Choudhury](https://github.com/kunalgoesbyken) |
| Reviewers (review changes from anyone who is not an author) | [Kunal Roy Choudhury](https://github.com/kunalgoesbyken) |
| Approvers (approve each signing request) | [Kunal Roy Choudhury](https://github.com/kunalgoesbyken) |

- Pull requests from other people are reviewed by the maintainer before they are merged.
- **Every release needs manual approval before it is signed.** A tag does not sign anything by itself. The approver checks that the build came from the tag in this repository, and then approves the request in SignPath.
- All team members must use multi-factor authentication for GitHub and for SignPath. The GitHub account of the maintainer has it on today. The SignPath account does not exist yet.
- If more people join, they are added to this table before they can approve anything.

## Privacy

Pith does not send what you type anywhere. The only things it contacts, and only these, are the model download and the update check (when you click it, when Pith starts and once a day, unless you switch it off; the installer copy also downloads the update from github.com). Both are described in [docs/privacy.md](privacy.md), and [docs/verify.md](verify.md) shows how to check them on your own PC. There is no telemetry, no account and no crash report. Because Pith does contact two named servers, this page links the full privacy statement instead of the one-line "will not transfer any information" statement.

## Installing and removing

Pith has an optional installer, `pith-setup.exe`, and it also runs as a single exe with no install. [docs/uninstall.md](uninstall.md) lists everything it writes and how to remove it. On each start it adds a Start menu shortcut, and it adds a start-at-login entry only if you turn on Start with Windows in Settings. Both are listed in the uninstall page.

## When signing starts

The release page and the README will then say what SignPath requires:

> Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/)

The publisher shown by Windows will be SignPath Foundation, not me.

## Problems

If you think a signed file is not what this page says, report it privately as described in [SECURITY.md](../SECURITY.md).
