# Changelog

All notable changes to Pith are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- Pith is now under the GPL-3.0 license. Version 0.1.0 was released under the MIT license and stays that way.
- Pith shows a suggestion when the model is fairly confident in the next word (`min_first_word_logprob` -1.0) or in the rest of a word you are typing (`min_word_end_logprob` -1.2). On the replay this saves 43% of keystrokes instead of 33%, and more first words are wrong (44% instead of 21%). Fewer, Normal and More in Settings move both numbers together. The rest of a word you are typing is matched to your letters the way the model reads them, so it no longer guesses odd endings.
- Each suggestion you type past without taking moves the confidence thresholds 10% closer to 0 in that app, up to three steps. Taking one resets it.
- A suggestion never stops before it holds a whole word.
- Asking with Ctrl+Shift+Space always shows the model's best guess.
- The welcome window and Settings have a new look, and Pith has a new icon, tray mark and logo.
- The README is shorter, with details moved into the `docs` folder. The speed and accuracy numbers were measured again for the new defaults.

### Added

- Fields are warmed up when you click into them, so the first suggestion in a new field takes about 40 to 150 ms.
- A keystroke cuts a warm-up short, and the tray says when there is too little text to suggest from.
- A new landing page.

### Fixed

- Suggestions no longer stop in an app after two or three ignored ones. The confidence thresholds could be pushed to 0, which no guess can reach.
- The window title no longer leaks into suggestions. Notepad names each tab after the first line of the document, so Pith could suggest "- Notepad". The title is now cut at the first " - " or " | " and left out when it repeats what you typed.
- Pith no longer ends with exit code 2170. It releases its drawing resources before it exits.
- The privacy lines in the README and on the site now match what Pith does.

## [0.1.0] - 2026-11-25

First release. Windows first, with an experimental Linux build.

### Suggestions

- Pause while you type and Pith shows the rest of your sentence in grey at the caret, in any text box. A small model runs on your CPU, with no account and no telemetry.
- Tab keeps all of the suggestion, Shift+Tab or Ctrl+Right keeps one word, and Esc hides it. Ctrl+Shift+Space asks for a suggestion right away. You can change these keys in `config.toml`.
- When an app gives no caret position, or one Pith cannot trust, the suggestion shows in a small pill under the field.
- Before closing punctuation such as `)` or `?`, Pith suggests the words that belong before it in a pill that starts at the caret.
- After a misspelled word, Pith offers the fix instead (`teh → the`) using the spell checker built into Windows, and Tab applies it.
- Reads the label of the box, the subject and recipient fields and the last message around it, so a reply knows what it replies to.
- An optional style memory, off until you turn it on, keeps the finished sentences in which you took a suggestion and uses them as examples in the same app. On Windows the file is encrypted.
- Works in many languages with the Standard and Large models.

### Models

- Three models to choose from: Small (271 MB download), Standard (397 MB) and Large (1107 MB). Pith picks one from your RAM and cores, and you can switch in Settings without a restart.
- Each model is downloaded once from a pinned revision on Hugging Face and checked against a SHA-256 before use.
- You can use your own GGUF file (`model_path`) or an OpenAI-compatible server (`remote_url`, only `https`, or `http` to this computer).
- On a CPU without AVX2, Pith says so instead of crashing.

### Controls

- The tray icon shows what Pith is doing, pauses it for 15 minutes, an hour or until you resume, and turns it off in the app you were just using.
- Check for updates in the tray makes one request to GitHub and installs nothing.
- A Settings window and a first-run welcome window with a practice box. Settings has suggestion frequency (Fewer, Normal, More), length, ghost text opacity, your stats, per-app switches, Start with Windows (off by default), Open data folder and Delete model and data.
- A Start menu shortcut, and a second launch opens the window of the running Pith.
- Pith pauses and frees the model while Windows battery saver is on.
- After 12 ignored suggestions in a row in one app, Pith pauses there until you resume it from the tray.
- Settings warns when another tool suggests in the same fields: Windows text suggestions, PhraseExpress or Lightkey.

### Privacy and safety

- Password fields, password managers, sign-in screens and terminals are never read. Code editors are off until you allow them.
- On Windows Pith installs no keyboard hook, so it never sees your keystrokes.
- Accepting a suggestion pastes through the clipboard, hidden from clipboard history, and then restores what you had. It never pastes over a clipboard that holds an image, files or other non-text data.

### Linux (experimental, X11 only)

- Run `pith --allow-accessibility` in an X11 session. Pith refuses to start in a Wayland session.
- Tray icon, desktop notices, Start at login and one instance per session, plus a `pith-linux-x86_64.tar.gz` release file.

### Releases

- Every release has `pith.exe`, a portable zip, the Linux tarball and a `SHA256SUMS` file, each with a GitHub build attestation. See [docs/verify.md](docs/verify.md).
- `pith.exe` is not code-signed yet.

[Unreleased]: https://github.com/kunalgoesbyken/pith/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/kunalgoesbyken/pith/releases/tag/v0.1.0
