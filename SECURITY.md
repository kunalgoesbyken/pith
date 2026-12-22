# Security policy

## Report a problem privately

Use GitHub private vulnerability reporting: open the [Security tab](https://github.com/kunalgoesbyken/pith/security/advisories/new) of this repository and choose **Report a vulnerability**. Only the maintainer can see the report. Please do not open a public issue or post it anywhere else until a fix is out.

Include what you did, what Pith did, the version (Settings sidebar on Windows) and your system. Do not attach text you typed or private files.

Pith is run by one person. I will try to answer within a week, and I will tell you if I cannot reproduce it. When a fix ships, I will credit you in the release notes unless you prefer not to be named.

## Supported versions

Only the latest release gets security fixes. A copy installed with `pith-setup.exe` updates itself; every other copy shows a notice, so install the new release by hand from the [Releases](https://github.com/kunalgoesbyken/pith/releases) page.

## What is in scope

- **Keyboard and accessibility access.** On Windows, Pith reads the focused field through UI Automation, registers hotkeys, and inserts text with the clipboard and `SendInput`. It installs no always-on keyboard hook; only for up to one second after an accept it holds back and replays keys typed in that gap, so they land after the inserted text. On Linux, it reads fields through AT-SPI, grabs keys with X, and `--allow-accessibility` switches desktop accessibility on. Bugs that read a field Pith should skip (password fields, password managers, blocked apps, its own windows), act in the wrong field or window, leave your clipboard changed, or leak what you typed are in scope.
- **The update check.** Pith checks `api.github.com` for the releases of this repository at start, once a day and from the tray item. A copy that is not installed with `pith-setup.exe` makes one request and installs nothing. The installer copy also fetches up to 10 `releases.win.json` files from `github.com`, downloads a newer package, checks its SHA-256 and applies it at the next start. A way to make the other copies download or run something, to apply a package that fails the checksum, or to contact anything other than `github.com` and `api.github.com`, is in scope.
- **The model download.** The model comes from Hugging Face at a pinned revision and is checked against a SHA-256 in the source. A way to get a different file accepted, or to write outside the models folder, is in scope.
- **Files Pith writes.** `config.toml`, `stats.toml`, `pith.log`, `style.bin` or `style.toml`, and the models. See [docs/privacy.md](docs/privacy.md) for what each holds.
- **The release files.** `pith.exe`, the portable zip and the Linux tarball, their `SHA256SUMS` and their build attestations. See [docs/verify.md](docs/verify.md).
- **`remote_url`.** Pith only accepts `https`, or `http` to the same computer. A way around that rule is in scope.

## What is not in scope

- Anything that needs a program already running as your user. Such a program can already read your screen and your files, and [docs/privacy.md](docs/privacy.md) says that it can read `style.bin`.
- Windows warnings about an unsigned program. See [docs/verify.md](docs/verify.md) and [docs/code-signing.md](docs/code-signing.md).
- Wrong or odd suggestions. Those are ordinary bugs; use the bug form.
- Problems in a third-party model file you chose yourself with `model_path`, or in a server you chose with `remote_url`.
- Reports from automatic scanners with no working steps.
