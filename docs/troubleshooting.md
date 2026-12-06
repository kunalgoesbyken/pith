# Why isn't Pith showing a suggestion?

Work down this list in order. The first item that matches is almost always the cause. The tray menu's top line (hover the tray icon on Linux) is Pith's own status, and most steps below say which line to look for.

1. **The model is still loading.** The status reads `Downloading the model: 120 of 271 MB, about 40 s left` or `Loading model`. The first start downloads the model once, so wait until the status reads `Ready` (the welcome window shows `Model ready`). If the download stops, the next start or Retry continues where it stopped. If it reads `Error: ...`, the model could not start (the message says why: no internet, no disk space or a damaged file), and Retry in the tray menu, or in the welcome window, tries again; `pith.log` in the data folder (Settings, Privacy & data, Open data folder) has the reason, and [config.md](config.md) explains `model`, `model_path` and `remote_url`.
2. **Pith is turned off.** The status reads `Turned off`. Turn on Suggest as I type in Settings, General, or press your Turn Pith on or off key if you set `toggle_key` (see [config.md](config.md)).
3. **Pith is paused.** The status reads `Paused until 14:35`, `Paused until you resume` or `Paused while battery saver is on`. Choose Resume in the tray menu. Battery saver ends the pause by itself when Windows turns battery saver off, or you can turn off `pause_on_battery_saver`.
4. **Pith paused itself in this app because you ignored its suggestions.** The tray menu has an item `Paused in <app> (ignored) - Resume`. Choose it. After `auto_pause_after` ignored suggestions in a row (12 by default) Pith stops in that app so it does not nag you. Turn it off with Pause after I ignore suggestions in Settings, General.
5. **Pith is off in this app.** The status reads `Skipped: turned off in this app`, and the tray item says `Turn on in <app>` or `Allow Pith in <app>`. This is the tray's `Turn off in this app` switch, the Apps page, or the 15 minute `Turn off in this app for 15 min` item, which switches itself back on (the tray then reads `Off in <app> until 14:35 - resume`). Code editors (Code, Cursor, devenv, JetBrains IDEs, zed) are off until you allow them. Terminals, password managers and sign-in screens are never read.
6. **It is a password field.** The status reads `Skipped: password field`. Pith never reads these fields, so there is nothing to fix.
7. **Pith skipped this spot on purpose.** The status says why: `not enough text yet` (type a few more words, or press the Suggest now key), `text is selected`, `text after the cursor` (Pith suggests at the end of a line or before closing punctuation, not in the middle of words), `composing text` (an input method is still open), `not prose` (a line of mostly symbols or numbers) or `no room for the suggestion`.
8. **The app runs as administrator.** Windows does not let Pith read or type into an elevated app. The status stays `Ready` and nothing shows. Start that app without Run as administrator.
9. **The app does not expose its text.** Pith reads the field through Windows UI Automation (AT-SPI on Linux). Apps that draw their own text, such as Google Docs, remote desktop windows, games and some custom editors, give Pith nothing to read. If Pith works in Notepad but not in an app, this is why.
10. **Another tool is suggesting in the same box.** Two suggestions fight over Tab. See the next section.
11. **Linux only: you are in a Wayland session.** Pith needs X11 and refuses to start under Wayland with the message `Pith needs an X11 session`. Choose the X11 session at the login screen (for example `Ubuntu on Xorg`). See [linux.md](linux.md).

If none of these matches, press Copy diagnostics in Settings, Privacy & data (on Linux run `pith --diagnostics`) and paste the result into an issue. It holds the version, system, model, your settings and the last 50 log lines. It never holds text you typed or the contents of any field; the address of a `remote_url` server and folder names under your home folder are replaced by `(hidden)`, and anything the log puts in quotes is cut out.

## Tab already does something else

Pith keeps the suggestion with Tab. Several tools take Tab for their own suggestions, so you can end up with two ghosts, or the other tool wins. Pith already stays quiet when any text follows the cursor (the tray reads `Skipped: text after the cursor`), which covers a longer grey suggestion from Gmail Smart Compose or Outlook on the web. In Chrome and Edge on Windows it now also stays quiet when that tool shows only a grey closing mark such as `.` or `?`, and the tray reads `Skipped: another tool is suggesting`. It cannot see a tool whose text is not in UI Automation, or any tool on Linux, Word or classic Outlook. Turn theirs off:

- **Word:** File, Options, Advanced, Editing options, untick `Show text predictions while typing`.
- **Outlook:** File, Options, Mail, Compose messages, untick `Show text predictions while typing`.
- **Gmail:** Settings (the gear), See all settings, General, Smart Compose, choose `Writing suggestions off`.
- **Edge:** open `edge://settings/languages` and turn off `Use text prediction`. Edge shows its grey text with a small Tab badge in plain text boxes.
- **Windows text suggestions:** Settings, Time & language, Typing, turn off `Show text suggestions when typing on the physical keyboard`. Pith's Settings page shows a Review button when this is on.

You can also move Pith to other keys in Settings, Shortcuts, or in `accept_keys` ([config.md](config.md)). When a suggestion is showing and you need a real Tab, press Esc and then Tab, or set a Tab pass-through key with `tab_through_key`.
