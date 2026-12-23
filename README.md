<p align="center">
  <img src="assets/icon.svg" width="80" height="80" alt="Pith logo">
</p>

<h1 align="center">Pith</h1>

<p align="center">
  <b>The rest of your sentence, in grey.</b><br>
  Local autocomplete for every text box. Free, open source, and nothing you type leaves your PC.
</p>

<p align="center">
  <a href="https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-setup.exe"><img alt="Download for Windows" src="https://img.shields.io/badge/Download_for_Windows-dd6528?style=for-the-badge"></a>
  <a href="#linux"><img alt="Install on Linux" src="https://img.shields.io/badge/Install_on_Linux-1c1814?style=for-the-badge"></a>
  <a href="https://pithtype.com"><img alt="Website" src="https://img.shields.io/badge/Website-f4efe6?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="https://github.com/kunalgoesbyken/pith/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/kunalgoesbyken/pith?label=release&color=dd6528"></a>
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/github/license/kunalgoesbyken/pith?color=1c1814"></a>
  <img alt="Windows 10 and 11, Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-1c1814">
  <img alt="No account, no telemetry" src="https://img.shields.io/badge/no_account-no_telemetry-1c1814">
</p>

<p align="center">
  <img src="assets/demo/pith-email.webp" width="800" alt="Pith in an email compose box in Chrome on Windows: grey words appear after the cursor and Tab keeps them">
</p>

<p align="center"><sub>A compose box in Chrome on Windows, typed at a normal pace. The grey words are Pith, and Tab keeps them. The text is made up, and the recording is made by an automated test on a GitHub Actions runner.</sub></p>

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>Stays on your PC</h3>
      A small model runs on your CPU. What you type is never sent anywhere. No account and no telemetry.
    </td>
    <td width="33%" valign="top">
      <h3>Light enough for any laptop</h3>
      Runs on the CPU by default. 8 GB of RAM is enough, and the smallest model needs about 430 MB of it. One 15 MB exe.
    </td>
    <td width="33%" valign="top">
      <h3>Tab to keep it</h3>
      Pause while you type and the rest of your sentence shows in grey. Tab keeps the next phrase, Esc hides it.
    </td>
  </tr>
</table>

## How it works

Pause while you type and Pith shows the rest of your sentence in grey at the caret.

- **Tab** keeps the next phrase, up to a comma or full stop, and the rest stays in grey for the next Tab. **Ctrl+Right** or **Shift+Tab** keeps one word. **Esc** hides it.
- **Ctrl+Shift+Space** asks for a suggestion right away. In an empty reply box with a message above it, it writes a short reply, and on a short line of shorthand like `mtg tmrw 3pm ok?` (Windows) it offers the line written out, to replace with Tab.
- After a misspelled word it offers the fix instead (`teh → the`), and Tab applies it.
- **Dictation** (Windows, off until you turn it on): hold Ctrl+Shift+F9, speak, let go, and the words are typed at the caret. It runs on this PC with a 44 MB English speech model, no internet and no account.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/shots/home-dark.webp">
    <img src="assets/shots/home-light.webp" width="720" alt="Pith Settings, Home page: Pith is on, pause buttons, today's words added and the last 14 days">
  </picture>
</p>

<p align="center"><sub>Settings follows your Windows theme. The numbers here are sample data.</sub></p>

## Where it works

| | |
|---|---|
| **Works** | Gmail in Chrome, Windows Notepad, Discord, Teams, Slack, and text boxes, search boxes and rich text boxes in Chrome and Edge on Windows. Automated tests also cover an Electron app. |
| **Not yet** | Google Docs. Suggestions in the middle of a line (Pith only suggests at the end of the text, or before closing punctuation). |
| **Never** | Password fields, password managers and sign-in screens. |

<p align="center">
  <img src="assets/demo/pith-notepad.webp" width="800" alt="Pith in Windows Notepad: grey words appear after the cursor and Tab keeps them">
</p>

<p align="center"><sub>Windows Notepad, typed at a normal pace.</sub></p>

## Install

### Windows 10 and 11

Download [`pith-setup.exe`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-setup.exe) and run it. It installs Pith for your account, without admin rights, and Pith then updates itself: it downloads each new version in the background and applies it the next time you start Pith (the tray says Update ready). Or download [`pith.exe`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith.exe) and run it: no install, and Pith only tells you about new versions. For a portable copy that keeps its settings and models next to it, unzip the `pith-<version>-x64-portable.zip` from the [latest release](https://github.com/kunalgoesbyken/pith/releases/latest) into a folder of your own and add a folder named `data` beside `pith.exe` ([how it works](docs/config.md)). On first start Pith downloads a model and shows a tray icon.

The files are not code-signed yet, so Windows may say the publisher is unknown. Click **More info**, then **Run anyway**. If Windows 11 says Smart App Control blocked it and offers no Run anyway button, Smart App Control only lets known programs run: turn it off in Windows Security, App and browser control, or build Pith from source (see [Smart App Control](docs/verify.md#smartscreen-and-smart-app-control)). You can [verify the download](docs/verify.md) first, and read the [code signing page](docs/code-signing.md).

With [Scoop](https://scoop.sh):

```powershell
scoop bucket add pith https://github.com/kunalgoesbyken/pith
scoop install pith
```

To remove Pith, see [docs/uninstall.md](docs/uninstall.md).

### Linux

Paste this in a terminal. It needs no sudo, checks the download against `SHA256SUMS`, and adds Pith to your app menu. Run it again to update, or add `--uninstall` to remove it.

```sh
curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh
```

Or use [`pith_amd64.deb`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith_amd64.deb) on Ubuntu and Debian, [`pith-x86_64.AppImage`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-x86_64.AppImage) anywhere, or the [`pith-linux-x86_64.tar.gz`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-linux-x86_64.tar.gz) tarball. Arch users can build the `pith-bin` package from `packaging/aur/PKGBUILD`; see [docs/linux.md](docs/linux.md).

Linux support is experimental. It runs on X11 and on Wayland under GNOME, KDE Plasma, sway and Hyprland. GNOME, the default on Ubuntu and Fedora Workstation, gives an ordinary app no way to draw above windows or take a key only while a suggestion shows, so there Pith uses a small GNOME Shell extension of its own: run `pith --install-gnome-extension` once (with the AppImage, `./pith-x86_64.AppImage --install-gnome-extension`), log out and back in, then start Pith. The Wayland path is new and has only been run on a headless GNOME Shell, KWin and sway in CI, not yet on a real GNOME, Plasma or Hyprland session. See [docs/linux.md](docs/linux.md).

Pith needs a CPU with AVX2 (most PCs since 2015). On an older Windows PC with AVX but no AVX2, such as a Core i7-2600K, install with `pith-setup.exe`: Pith notices the CPU, switches itself to a build made for it, which is slower, and keeps it updated.

## Settings

<table>
  <tr>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/shots/general-dark.webp">
        <img src="assets/shots/general-light.webp" alt="Settings, General: suggest as I type, when to suggest, how often, suggestion length">
      </picture>
      <p align="center"><b>General</b>: when, how often and how long</p>
    </td>
    <td width="50%" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="assets/shots/privacy-dark.webp">
        <img src="assets/shots/privacy-light.webp" alt="Settings, Privacy and data: what Pith keeps and how to clear it">
      </picture>
      <p align="center"><b>Privacy &amp; data</b>: what Pith reads, with a switch for each source</p>
    </td>
  </tr>
</table>

More in [Using Pith](docs/using-pith.md): the tray, the pill, typo fixes, nearby text, asking about what is on screen and your style.

## Privacy

- What you type is read from the focused field and the labels around it, kept in memory, never sent.
- Connected sources (calendar from a .ics file or secret iCal address, classic Outlook, Thunderbird) are off until you turn each on. They are read straight into this PC, kept encrypted for at most 30 days and never sent. The only network use is the one iCal address you paste.
- Waiting for you (Windows) is off until you turn it on. It only reads sentences Memory already keeps, decides with fixed rules on this PC, and never sends or clicks anything.
- Your style is off until you turn it on. Then the sentences stay on this PC, encrypted on Windows.
- Dictation records from the microphone only while you hold its key (or after a tap locks it, until the next press or 60 seconds), keeps the sound in memory, never saves it, and never starts in a password field.
- The network is used once for the model download, one more time for the 44 MB speech model if you turn on Dictation, and for update checks: when you click Check for updates, when Pith starts and once a day (switch it off in Settings, General). Only a copy installed with `pith-setup.exe` downloads and applies updates; the others show a notice.
- Password fields and password managers are never read, and nothing is kept from sign-in screens.
- On Windows, suggestions are hidden from screen sharing, screenshots and recordings by default (Settings, Privacy & data).
- On Windows there is no always-on keyboard hook. For one second at most after each accept, and three seconds at most in a row, a short-lived one keeps the keys you type in that moment in order behind the inserted text. It passes every key on unchanged and never logs or saves it.
- No telemetry.

The full table is in [docs/privacy.md](docs/privacy.md). To check it on your own PC, see [Check it yourself](docs/verify.md#check-it-yourself-pith-makes-no-network-calls-except-these).

## Models

| In Settings | `model` in `config.toml` | Made by | Download | Memory | Speed | Accuracy | License |
|---|---|---|---|---|---|---|---|
| Granite 4.0 350M | `granite4-350m` | IBM | 237 MB | ~430 MB | Very fast | Fewer mistakes | Apache 2.0 |
| Qwen3 0.6B | `standard` | Alibaba Qwen | 397 MB | ~590 MB | Very fast | Fewer mistakes | Apache 2.0 |
| Qwen3 1.7B | `large` | Alibaba Qwen | 1107 MB | ~1270 MB | Fast | Fewer mistakes | Apache 2.0 |
| Qwen3.5 2B | `qwen3.5-2b` | Alibaba Qwen | 1274 MB | ~1910 MB | Moderate | Fewest mistakes | Apache 2.0 |

Dictation uses one more model, for speech only: Whisper tiny.en by OpenAI (MIT licence), 8-bit, 42 MB plus 2.4 MB of word lists, downloaded when you turn on Dictate with my voice. A 10 second clip is written in about 2 seconds on a GitHub Actions runner ([docs/benchmarks.md](docs/benchmarks.md#dictation)). Its voice detector is Earshot, and the trimming method follows Handy ([notices](THIRD-PARTY-NOTICES.md)).

Pith picks Granite 4.0 350M, Qwen3 0.6B or Qwen3 1.7B from your RAM and cores. Settings, Model lists all four, and you can download, switch and delete them there. Speed and Accuracy are the bars Settings shows, from the same typing test run for every model; the numbers are in [docs/benchmarks.md](docs/benchmarks.md#every-model-same-machine). Memory is the peak private memory of Pith while the model is loaded and answering. All four are base models.

## How Pith compares

Checked on 30 November 2026. Prices and limits change, so check the links.

<details>
<summary><b>Pith, Cotypist, Lightkey, Windows text suggestions and Grammarly side by side</b></summary>

<br>

| | Pith | [Cotypist](https://cotypist.app/pricing) | [Lightkey](https://www.lightkey.io/editions) | [Windows text suggestions](https://support.microsoft.com/en-US/accessibility/windows/enable-text-suggestions-in-windows) | [Grammarly](https://www.grammarly.com/plans) |
|---|---|---|---|---|---|
| Price or cap | Free, no word cap, no account, GPL-3.0 | Free up to 100 accepted words a day. $6 a month or $72 a year to remove the cap | $49.95 a year or $229.95 once, after a 30-day trial | Free, part of Windows | Free plan with 100 AI prompts a month. Paid plan about $12 a month billed yearly |
| Local or cloud | On your CPU. Nothing you type leaves the PC | On your Mac, not in the cloud | On your PC, offline, by its own description | Microsoft's page does not say | Cloud. It needs an internet connection |
| Platforms | Windows. Linux is experimental | Mac only, Apple Silicon. Windows has a waitlist | Windows | Windows 10 and 11 | Windows, Mac, browsers, phones, Office, Google Docs |
| Size | One 15 MB exe, a 237 MB to 1.3 GB model, about 430 MB to 1.9 GB of RAM | About 1 to 2 GB of memory | Not stated | Built in | Not stated |

</details>

What the others do better:

- **macOS.** Cotypist runs on Mac. Pith has a Mac build that runs in CI, but no release ships it yet and it has not been tried on a real Mac.
- **More languages.** Lightkey says it works in more than 80 languages. Pith has four models and publishes what it measured in nine languages in [docs/benchmarks.md](docs/benchmarks.md); Hindi and Chinese are its weakest.
- **Longer predictions.** Lightkey predicts up to 18 words ahead. Pith suggests up to 6 words by default and 10 with Length set to Long.
- **More controls on the paid Cotypist plans.** Custom instructions, suggestions in the middle of a line, a list of alternatives and clipboard awareness. Pith has none of these, and only suggests before closing punctuation, not before other text.
- **Nothing to install.** Windows text suggestions is already in Windows. Settings warns you if it clashes with Pith.
- **A different job.** Grammarly checks and rewrites your writing in many more places. Pith only finishes your sentence.
- **A longer app list.** Cotypist publishes which apps work, which work in part and which do not. Pith's list is [above](#where-it-works) and still short. Pith's exe is also not code-signed yet.

## Docs

- [Using Pith](docs/using-pith.md): the tray, Settings, the pill, typo fixes, nearby text and your style
- [Config](docs/config.md): every key in `config.toml`
- [How it works](docs/architecture.md): internals, building, tests and the roadmap
- [Verify your download](docs/verify.md): checksums, build attestations, and how to check that Pith makes no network calls
- [Code signing policy](docs/code-signing.md): where signing stands
- [Troubleshooting](docs/troubleshooting.md): why a suggestion is not showing
- [Uninstall](docs/uninstall.md): everything Pith writes, and how to remove it
- [Test checklist](docs/test-checklist.md): what to test before a release or a launch
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md) and [Code of conduct](CODE_OF_CONDUCT.md)

## Build

```
cargo build --release
cargo test --workspace
```

Needs Rust (MSVC toolchain), CMake and libclang. Details in [docs/architecture.md](docs/architecture.md#build-and-test).

For the optional GPU runtime, see [Vulkan build instructions](docs/architecture.md#gpu-inference).

Want to help? Start with [CONTRIBUTING.md](CONTRIBUTING.md). Found a bug or an app where Pith does not work? [Open an issue](https://github.com/kunalgoesbyken/pith/issues/new/choose).

## Code signing policy

Pith's releases are not code-signed, so Windows may still warn you. The SignPath Foundation turned down my application for free open-source signing on 2026-12-09, and I will apply again when the project is older. Until then, every release file carries a GitHub build attestation and is listed in `SHA256SUMS`, which tell you which commit of this repository built it. Details are in [docs/code-signing.md](docs/code-signing.md), and [docs/verify.md](docs/verify.md) shows how to check a download.

Privacy policy: [docs/privacy.md](https://github.com/kunalgoesbyken/pith/blob/master/docs/privacy.md). In short, Pith sends nothing about what you type anywhere. It only contacts Hugging Face to download the model, and GitHub to check for updates: when you click Check for updates, when Pith starts and once a day (on by default, switch it off in Settings, General).

## License

[GPL-3.0](LICENSE)
