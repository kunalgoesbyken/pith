<img src="assets/icon.svg" width="72" height="72" alt="Pith logo">

# Pith

Local autocomplete for every text box. Pause while you type and Pith shows the rest of your sentence in grey at the caret.

- Tab keeps all of it, Shift+Tab or Ctrl+Right keeps one word, Esc hides it.
- Ctrl+Shift+Space asks for a suggestion right away.
- After a misspelled word it offers the fix instead (`teh → the`), and Tab applies it.

A small model runs on your CPU. No account, no telemetry, no GPU; 8 GB of RAM is enough. Windows today, Linux with X11 is experimental, macOS is planned.

<img src="assets/demo/pith-gmail.gif" width="800" alt="Pith in a Gmail reply in Chrome on Windows 11: grey words appear after the cursor and Tab keeps them">

*Gmail in Chrome on Windows 11. Typing sped up; the grey words and Tab are at real speed. The text is made up.*

<img src="assets/demo/pith-notepad.gif" width="800" alt="Pith in Windows Notepad: grey words appear after the cursor and Tab keeps them">

*Windows Notepad. Typing sped up; the grey words and Tab are at real speed.*

**Works in:** Gmail in Chrome, Windows Notepad, and text boxes, search boxes and rich text boxes in Chrome on Windows. Not working yet: Google Docs.

> **Linux:** X11 only, and experimental. Pith will not start in a Wayland session, and Wayland is the default on GNOME, Ubuntu 26.04 and Fedora. Pick an X11 session at login if your desktop still offers one. See [docs/linux.md](docs/linux.md).

Website: [pith-smoky.vercel.app](https://pith-smoky.vercel.app)

## Install

**Windows 10 and 11:** download [`pith.exe`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith.exe) and run it. On first start it downloads a model and shows a tray icon. The exe is not code-signed yet, so Windows may say the publisher is unknown: click More info, then Run anyway. [Verify the download](docs/verify.md) first if you like; see the [code-signing plan](docs/code-signing.md). To remove Pith, see [docs/uninstall.md](docs/uninstall.md).

**Linux, X11 session:** paste this in a terminal (no sudo; it checks the download against `SHA256SUMS` and adds Pith to your app menu):

```sh
curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh
```

Or use [`pith_amd64.deb`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith_amd64.deb) on Ubuntu and Debian, or [`pith-x86_64.AppImage`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-x86_64.AppImage) anywhere. Pith does not run on Wayland yet; see [docs/linux.md](docs/linux.md).

Pith needs a CPU with AVX2 (most PCs since 2015).

## Privacy

- What you type is read from the focused field and the labels around it, kept in memory, never sent.
- Your style is off until you turn it on. Then the sentences stay on this PC, encrypted on Windows.
- The network is used once for the model download, and for update checks you start yourself.
- Password fields, password managers and sign-in screens are never read.
- On Windows there is no keyboard hook, so Pith never sees your keystrokes.
- No telemetry.

The full table is in [docs/privacy.md](docs/privacy.md). To check it on your own PC, see [Check it yourself](docs/verify.md#check-it-yourself-pith-makes-no-network-calls-except-these).

## Models

| Model | Download | Memory | Per keystroke | Keystrokes saved |
|---|---|---|---|---|
| Small, English first | 271 MB | ~370 MB | 59 ms | 40% |
| Standard, many languages | 397 MB | ~590 MB | 83 ms | 43% |
| Large, saves the most | 1107 MB | ~1270 MB | 221 ms | 48% |

Pith picks one from your RAM and cores, and you can switch in Settings. Median on one 8-core PC; more in [docs/benchmarks.md](docs/benchmarks.md).

## How Pith compares

Checked on 30 November 2026. Prices and limits change, so check the links.

| | Pith | [Cotypist](https://cotypist.app/pricing) | [Lightkey](https://www.lightkey.io/editions) | [Windows text suggestions](https://support.microsoft.com/en-US/accessibility/windows/enable-text-suggestions-in-windows) | [Grammarly](https://www.grammarly.com/plans) |
|---|---|---|---|---|---|
| Price or cap | Free, no word cap, no account, GPL-3.0 | Free up to 100 accepted words a day. $6 a month or $72 a year to remove the cap | $49.95 a year or $229.95 once, after a 30-day trial | Free, part of Windows | Free plan with 100 AI prompts a month. Paid plan about $12 a month billed yearly |
| Local or cloud | On your CPU. Nothing you type leaves the PC | On your Mac, not in the cloud | On your PC, offline, by its own description | Microsoft's page does not say | Cloud. It needs an internet connection |
| Platforms | Windows. Linux on X11 is experimental | Mac only, Apple Silicon. Windows has a waitlist | Windows | Windows 10 and 11 | Windows, Mac, browsers, phones, Office, Google Docs |
| Size | One 7.4 MB exe, a 271 MB to 1.1 GB model, about 370 MB to 1.3 GB of RAM | About 1 to 2 GB of memory | Not stated | Built in | Not stated |

What the others do better:

- **macOS.** Cotypist runs on Mac. Pith does not.
- **More languages.** Lightkey says it works in more than 80 languages. Pith has three models and publishes what it measured in nine languages in [docs/benchmarks.md](docs/benchmarks.md); Hindi, Japanese and Chinese are its weakest.
- **Longer predictions.** Lightkey predicts up to 18 words ahead. Pith suggests up to 6 words by default and 10 with Length set to Long.
- **More controls on the paid Cotypist plans.** Custom instructions, suggestions in the middle of a line, a list of alternatives and clipboard awareness. Pith has none of these, and only suggests before closing punctuation, not before other text.
- **Nothing to install.** Windows text suggestions is already in Windows. Settings warns you if it clashes with Pith.
- **A different job.** Grammarly checks and rewrites your writing in many more places. Pith only finishes your sentence.
- **A published app list.** Cotypist publishes which apps work, which work in part and which do not. Pith's tests run in Chrome, Edge, an Electron app and Notepad; Gmail, Slack, Teams, Outlook and Word are not tested yet. Pith's exe is also not code-signed yet.

## Linux

Experimental, X11 only: run `pith --allow-accessibility`. It will not start on Wayland. See [docs/linux.md](docs/linux.md).

## Docs

- [Using Pith](docs/using-pith.md): the tray, Settings, the pill, typo fixes, nearby text and your style
- [Config](docs/config.md): every key in `config.toml`
- [How it works](docs/architecture.md): internals, building, tests and the roadmap
- [Verify your download](docs/verify.md): checksums, build attestations, and how to check that Pith makes no network calls
- [Code signing policy](docs/code-signing.md): where signing stands
- [Troubleshooting](docs/troubleshooting.md): why a suggestion is not showing
- [Uninstall](docs/uninstall.md): everything Pith writes, and how to remove it
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md) and [Code of conduct](CODE_OF_CONDUCT.md)

## Build

```
cargo build --release
cargo test --workspace
```

Needs Rust (MSVC toolchain), CMake and libclang. Details in [docs/architecture.md](docs/architecture.md#build-and-test).

## License

[GPL-3.0](LICENSE)
