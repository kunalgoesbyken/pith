# Changelog

All notable changes to Pith are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Windows: Settings, Memory has an Import button next to Export. It adds the items of a file that Export wrote, with their original times, so a new PC can start with the old notes. Items older than 30 days, ones that look private, ones from apps or windows you keep out, ones you forgot and ones already saved are skipped, and one notice says how many of each. A file that is not an Export file changes nothing.

### Changed

- `pith.log` lines now start with a readable UTC time instead of milliseconds since 1970.
- Editors and terminals now show their real names (Visual Studio, IntelliJ IDEA, PyCharm, PowerShell, Windows Terminal, GNOME Console and more) in Settings, the tray menu and Memory, instead of the program name.
- A shortcut in `config.toml` that Pith cannot read now names the key or modifier that is wrong and says which ones work.
- Linux: Pith now tells you at start when settings that only work on Windows are turned on, the way it already did on macOS.
- Linux: a portable copy keeps the remote-control permission token in its `data` folder. A token saved earlier in `~/.local/share/pith` is still read, so nobody is asked again.
- Windows: Settings now says the calendar is read from 1 day back to 14 days ahead (it said yesterday to two weeks ahead), a calendar over 16 MB gets the same "The calendar file is larger than 16 MB" message as elsewhere, and the About page says "3 messages" instead of "three".
- `docs/config.md` now lists `private_titles` with the settings that pause Pith when they cannot be read.
- Windows: when Pith cannot read the calendar address you pasted, the message now says what to do. A 401, 403, 404 or 410 says the address may have been reset and to copy the secret address again, a busy calendar service or a timeout says Pith will try again in a few minutes, and the status code stays in the text.
- Windows: pith.log now says how many calendar events were skipped because of a repeat rule Pith does not support or a time zone the file does not define. It shows no event text.

### Fixed

- `pith --model` with a file that does not exist now says `--model: no file at <path>`, and `pith.log` names the `config.toml` settings that were ignored.
- A confidence threshold above 0 in `config.toml` (`min_first_word_logprob`, `min_word_end_logprob`, `min_continue_logprob`) no longer turns suggestions off without a word. Pith uses the default and says the value must be 0 or below.
- About you now also knows closings such as `All the best,`, `Yours faithfully,`, `Liebe Grüße,`, `Un saludo,`, `Cordialement,`, `Cordiali saluti,`, `Atenciosamente,` and `Met vriendelijke groet,`, so a saved `Sign-off: Cordialement, Marie` is accepted and the name comes after the closing. Windows only.
- Your style: with `people_memory` on, greetings such as `Bonjour Marie,`, `Lieber Max!` and `Ciao Marco!` now tell who you write to, and `Hallo Zusammen,` or `Hola Todos,` are not read as a person.
- Windows: fact check stays quiet about sentences that name more time zones (`EET`, `MSK`, `KST`, `NZST`, `AEDT`, `HST`, `SAST` and others), and reads amounts in more currencies (`SGD 500`, `KRW 50,000`, `₩ 50,000`, `₽`, `฿`, `₺`, `₱`) and `Rs 5 cr` or `Rs 2 lacs`.
- Windows: fact check reads times written with a dot, such as `3.30pm` and `10.15 am`, like `3:30 pm`. A number with a dot and no am or pm is still a plain number. The Waiting list reads them too.
- Windows: connected mail (Thunderbird) now cuts quoted replies and phone signatures at the German, French, Spanish, Portuguese and Italian reply line (`Am ... schrieb ...:`, `Le ... a écrit :`, `El ... escribió:`, `Em ... escreveu:`, `Il giorno ... ha scritto:`), the original-message line and `Gesendet von meinem iPhone` style lines, as it already did in English.
- Site: the home page now prints and saves as PDF with every section, the chart bars and the tiles visible, the dark "Made for an ordinary laptop" block readable on white, and no top bar over the text.

## [0.5.0] - 2026-12-24

### Added

- Suggestions in the middle of a line. With words after the caret, Pith suggests words that fit between what you wrote and what follows, in the pill under the caret. It does this only while you type at that spot, never inside a word, and Tab leaves the text after the caret where it is. Clicking or arrowing into old text starts nothing, and Ctrl+Shift+Space still asks right away (not inside a word). Typo fixes, rough notes and reply drafts still work only at the end of a line, and a sentence finished this way is not added to Your style.
- The status says `Skipped: text after the cursor, not typing here` after you move into text without typing, and `Skipped: cursor is inside a word` inside a word.
- Pith now also stays quiet when another tool shows grey text, not only a grey closing mark, after the caret. Linux reads that colour too. macOS and Scintilla editors give none, so Pith cannot see the other tool there.
- Windows: Settings, Home has a "Why is nothing showing?" row for the app you were just using. It says in plain words what Pith knows, with one button to fix it where there is one, and Report this opens the bug form with your version, system and that reason filled in. You read it and press Send yourself; no text you typed, window title or file path is in it. Copy diagnostics gets the same reason on a "Why nothing shows" line.
- The status now says `Skipped: nothing good to suggest this time` also when the model offered nothing worth showing while you type (it used to stay `Ready`), `Skipped: the model gave an error` when the model or a remote server answered with an error, and `Skipped: cannot find the text cursor` when the app gives no cursor position.
- The bug report form starts its Operating system and Type of text field lists on "Choose one", so a list you skip is no longer read as Windows 11 or a search bar.
- Windows: Settings, Home has an optional "Waiting for you" list, off by default, with one line and a count in the tray menu. It shows things you said you would do and named a day for in the same sentence, like "I'll send the deck by Friday", from sentences Memory kept. English only. Done and Not this are remembered, forgetting in Memory removes items, and nothing is sent or clicked.
- Windows: Settings, Apps has "Only in the apps I pick". Pith then stays off everywhere else, including in apps you install later.
- Windows: pressing Esc on a spelling fix now keeps that word quiet after a restart too. Settings, General lists these words, each with a Forget button.
- Windows: when the first download fails, the welcome window offers "Use a model file" next to Retry.
- Windows: the suggestion follows the text when you move or resize the window or scroll, and hides at once when you switch or minimize the window.
- Windows: when the app in front runs as administrator, the status says so instead of "Ready".
- Windows: the welcome window offers "Start Pith when I sign in", already on for the installed copy. Older installs get one notice about it.
- Pith tells you once when it stops suggesting in an app because you ignored its suggestions. The status names the reason, Home has a Resume button, and the pause ends by itself after an hour.
- Windows: after a crash Pith restarts once on its own, and the next start says so and points to Copy diagnostics.
- Windows: starting a different version while Pith runs names both versions and offers to switch.
- Windows: Settings, Apps has one choice for each app: Normal, Not kept or Private. Not kept saves nothing from the app; Private also keeps text from other apps out of its suggestions. You can set it before anything was saved.
- Windows: you can list words that keep a window out, in any language, or pick "Keep nothing from this window" in the tray menu. Suggestions there still work.
- Windows: Settings, Memory can forget the last hour, today, one window or every search result. What you forget also leaves Recent work and Your style at once and does not come back from the same window. Asking to forget every search result now asks you first.
- Every archive and installer now carries the licence texts of the libraries inside it, in `THIRD-PARTY-LICENSES.txt`.

### Changed

- Dictation finds speech with Earshot 2.0, the newer version of the detector it already used. Pith still counts a frame as speech at the same 0.5 score.
- "Suggest as I type" is now called "Turn Pith on", because switching it off also stops Suggest now.
- "Pause until tomorrow" is now called "Pause until midnight", which is when it ends.
- Windows: a text box that nobody touches is read about once a second instead of four times, which cuts Pith's background work there by about 80 percent.
- Windows: Notepad++ and other Scintilla editors are read up to the caret instead of copying the whole document each time.
- Changing only the thread count or the context size reloads in about 0.2 seconds instead of 0.8, and changing only the idle unload time no longer reloads the model.
- `context_chars` can be at most 20000.
- Only typing something other than the suggestion counts as ignoring it, and so does Esc. Backspace, clicking and pasting do not.
- A pause you choose, for suggestions or for memory, now lasts through a restart and still ends at the time you picked.
- Copy diagnostics always lists the apps Pith has seen and why it stayed quiet there. Your word lists (hidden window words, spelling words to skip, app lists) show only how many entries they hold.
- Windows: uninstalling the installed copy removes the downloaded models, the logs and what Pith learned. Your settings and a Models folder you chose stay. Updates never remove anything.
- Windows: Tab and Shift+Tab keep their normal job in single-line fields, dialogs, table cells and lists. Pith uses another accept key there (Ctrl+Right by default) and the key hint shows it. Boxes with more than one line, and chat boxes, keep Tab.
- Pith no longer suggests a number, date, price or phone number that is not in the text around it, unless the model is nearly sure. Numbers you typed, or that are in a remembered note, still complete.
- Replies are checked before they show. Pith shows nothing for a reply that repeats itself, copies the message, holds a placeholder, is in another script, is cut off or states a number it was never given. A reply with no source is marked as a draft.
- When the Suggest now key finds nothing good to show, the status says "nothing good to suggest this time".
- An app you told Pith not to remember is now also left out of Recent work and Your style, and what it had learned there is removed.

### Fixed

- Windows: Pith no longer goes quiet in a text box after the app was too slow to answer a few times. It forgot the box and ignored your typing until you clicked somewhere else. It now tries again for about ten seconds.
- Windows: a sentence you type while the app is slow is now saved to Memory. Edge, for example, can hand over 12 or more letters at once, and Pith took that for a paste and dropped the sentence. Pith now also counts how often the text cursor moved, so many letters with as many moves are typing and a paste still is not saved. No key is read for this.
- A model download that stopped no longer loses what it had saved when Hugging Face refuses the next try (for example error 403 or 404 behind a work network) or when a sign-in page of a guest network answers instead of the file. Before, Pith deleted the saved part and started again from zero. A part with nothing saved in it is also no longer shown in Settings as "Part of it is already downloaded".
- A reply no longer ends with a second "My reply to this message:" line that the model sometimes writes after the answer.
- Adding a word to Windows to keep out now also removes text kept earlier, and sentences Your style learned, from windows whose title has the word after the first dash, such as `Inbox - Gmail - Google Chrome` for `gmail`. Text kept by older versions has only the part before the dash and is removed only if the word is in that part.
- Forgetting the last hour, today or one window now also removes the sentences Your style learned in that time or window. Sentences learned by older versions have no time or window and stay until you forget them one by one.
- When Recent work and Memory both hold the same text, Forget this item in the tray is offered again, and it removes both copies.
- Settings, Apps, Set an app apart lists only apps that are on Normal, so picking one can no longer quietly weaken Private.
- Windows: Forget results and forgetting a connected source (a pasted Calendar link or address cannot be shown again) now ask first.
- Linux: Pith no longer starts Fcitx5 when it is only installed. It checks that Fcitx5 is running before asking which input method is active.
- Linux: in a one-line text box the suggestion is drawn at the caret again instead of wrapping onto a second line below the box.
- Windows: releasing Shift or Alt while an accept waits no longer turns the paste into Ctrl+Shift+V.
- Windows: holding the accept key no longer gives its repeats back as Tabs, and keys typed around the one-second hold limit stay in order.
- A failed accept is now told once per app, like an ignored one.
- macOS: holding Tab while Pith waits for a slow read no longer sends extra Tabs to the app.
- macOS: input methods without modes now count as composing, so Pith stays quiet in them.
- With Recent work and Memory both on, Pith again uses what you just read or wrote. The same sentence was kept twice, so its words looked too common to count.
- Windows: Settings choice buttons now tell screen readers which setting they belong to, such as "How often: Fewer" instead of just "Fewer", so choices like "Normal", "Never" and "4" are clear on their own. The buttons look the same as before.
- Windows: Pith now works in Notepad++ and other editors built on Scintilla. Their text box does not offer a text caret to Windows accessibility, so Pith used to skip them. When that happens Pith now reads the text around the caret straight from the editor, for documents up to 1,000,000 bytes, and it still reads nothing in password fields or apps you blocked. Pith needs the same rights as the editor, so an editor started as administrator is still skipped unless Pith runs as administrator too. Thanks to Probrogit for the first version.
- macOS: Pith now says when the key tap cannot start or Accessibility is turned off, with a button that opens the right System Settings page, and asks for Input Monitoring when macOS needs it.
- macOS: after an update, Pith tells you to remove the old Accessibility entry and add it again, and `install-macos.sh` clears the old entry for you.
- macOS: the app has an icon, and Start at login is refused from a temporary Downloads copy.
- macOS: Pith lists the settings that do nothing on macOS yet, and letter shortcuts and the paste key follow your keyboard layout.
- macOS: a failed start now shows its reason.
- Qwen3.5 2B and other hybrid models no longer re-read the whole text on every key. Pith keeps a saved copy of the model state a few words back, so a keystroke reads about 4 new tokens instead of all of them. On the test runner Qwen3.5 2B went from 837 to 162 ms per keystroke, and Settings now rates its speed Moderate instead of Very slow.
- A built-in model file that downloaded at the right size but will not load is now checked against its SHA-256 and downloaded again. A file that is intact but still will not load stops retrying by itself; Retry in the tray still works.
- `remote_url` may now end in `/v1`, and Pith no longer follows a redirect from the remote server.
- A portable copy no longer adds the Start with Windows entry.
- Starting Pith while it already runs no longer touches `pith.log`.
- The home page download buttons now give the installer, `pith-setup.exe`, instead of the portable `pith.exe`, which does not update itself.
- Docs: the network-call list in the verification guide now includes the search model, the speech model and the calendar address. The notices page covers llama.cpp and the search model, and a script writes the list of crates with their licences. The pause, battery saver, GPU and model-size details are corrected, and winget is removed until the package is accepted.
- Linux: a Pith that cannot start, or is refused, now shows the reason in a desktop notice and writes it to `pith.log`. From the app menu, the AppImage or autostart it used to do nothing visible.
- Linux: on Wayland the suggestion is now drawn in light text when the desktop prefers a dark theme. It was always dark text.
- Linux: Pith now says once, in a notice and in `pith.log`, that it cannot suggest in Firefox, Thunderbird, LibreWolf and Tor Browser on Wayland.
- Linux: on GNOME without a tray, Pith shows its menu (status, pause, resume, start at login, quit) in the top bar.
- Linux: Pith now notices when GNOME Shell is running an older copy of its extension, updates the placed files and asks you to log out and back in.
- Linux: GNOME no longer needs a window-position call for every field read, and the extension no longer breaks on GNOME Shell 47.0 and 47.1.
- Linux: on sway and Hyprland, a Pith that is killed hard no longer leaves Tab and Esc dead; the dead binding removes itself on its first press. Pith refuses to start there without `dbus-send`, and the deb and AUR package depend on `dbus`.
- Website: screen readers no longer hear the replay Pause button as a pressed toggle, and they now announce when the Linux install command has been copied. The logo in the top bar and footer no longer shares one id.
- Windows: the first download works on company networks that inspect traffic, because Pith now trusts the certificates in the Windows store.
- The model download checks for free disk space before it starts, and says how much is missing.
- The status says "Loading model" while a model that was unloaded to save memory comes back, instead of "Ready".
- A remote server that stops answering now shows as an error with a Retry button, and the error clears by itself when the server answers again.
- Windows: private browser windows are recognised with Memory off too, so Your style no longer learns from what you type in them.
- Windows: the ghost text opacity bar starts at the faintest readable level, so every position on it changes something.
- Windows: Tab now works when the clipboard holds something Pith cannot save, such as a very large copy. Pith types the suggestion and leaves the clipboard alone. It used to do nothing.
- Windows: a clipboard format Pith cannot read is no longer lost when you keep a suggestion.
- Windows: when replacing a misspelled word fails, the word is no longer left selected, so the next key does not delete it.
- Windows: in apps that answer slowly, Tab keeps the suggestion instead of moving to the next field.
- Windows: keeping several suggestions in a row no longer stalls for ten seconds in apps that read the clipboard from a helper process.
- Changing the model no longer stops suggestions while the new one downloads. The old model keeps working until the new one is ready to load.
- With your own server, a request that is out of date no longer holds up the next one.
- Preparing one text box stops as soon as you move to another, so its first suggestion comes sooner.
- Linux and macOS: Pith stays quiet and leaves Tab alone while an input method for Chinese, Japanese or Korean is in use. On Linux this covers IBus and Fcitx5; Pith comes back when you switch to a plain keyboard layout.
- Linux and macOS: a held accept key now waits as long as reading the text box really takes, up to one second, and an app never gets both a Tab and the suggestion.
- Linux and macOS: the suggestion stays inside the text box instead of running across the screen.
- The docs now say that Hide from screen sharing and Write out rough notes do nothing on Linux and macOS.
- Windows: the status says "cannot read this text box" instead of "Ready" when Pith cannot read a text box.
- A saved file that cannot be opened now shows one notice and is kept, not dropped in silence.
- Every "Run anyway" hint now also explains Smart App Control.
- Windows: keys you type right after accepting a suggestion now land after the inserted text, so Tab then Enter sends the whole message. For up to one second Pith holds those keys back with a short-lived keyboard hook, removes it right after, and never logs or saves them. If another window comes to the front in that second, the held letters are dropped and not typed there.
- Windows: a spelling fix no longer loses the word you type while it is being applied.
- Windows: the suggestion wraps at the edge of the text box, not the page window.
- Windows: when an app ignores an accepted suggestion, Pith says so once, does not count it, and carries on.
- After you undo an accepted suggestion, the same suggestion does not come back until you type.
- Windows: Pith no longer risks a crash or a lost clipboard when Ask copies its sources at the same moment as Pith gives your clipboard back.
- Private browser windows and sign-in pages are recognised in every language Chrome, Edge, Firefox and Brave ship, not only in English.

## [0.4.4] - 2026-12-14

### Added

- Linux: Pith now runs on GNOME on Wayland, the default on Ubuntu and Fedora Workstation. GNOME gives an app no way to draw above windows or take a key only while a suggestion shows, so Pith ships a small GNOME Shell extension that does those jobs and reports the focused window's position. Run `pith --install-gnome-extension` once, log out and back in, then start Pith; Pith never installs it on its own. Only Pith can use the extension. Tested in CI on a headless GNOME Shell 46. See [docs/linux.md](docs/linux.md).

### Fixed

- Windows: Pith no longer switches on Chrome's accessibility mode just because Chrome is open. Until now the first read of Chrome, which happened when it came to the front, when Pith started or when you changed a setting, turned that mode on for every tab until Chrome was restarted, and on busy pages that costs Chrome a few extra milliseconds of freeze at a time even when you are not typing. Pith now leaves Chrome, Edge and Brave alone until you click in one, until another tool such as a screen reader has already switched the mode on, or until you press one of Pith's keys there. Suggestions in a text box you clicked into still appear the same way. The one gap: a text box that only got keyboard focus on a fresh page (an auto-focused search box, Tab into a field) gets no suggestion until the first click in that Chrome.
- Windows: Pith no longer skips every app on a PC where Pith and the app run with the same rights, such as a PC with User Account Control turned off or Pith started as administrator. It used to treat any app whose token was elevated as out of reach, so on those PCs the status stayed Ready and nothing showed anywhere. It now skips an app only when the app runs with more rights than Pith, which is the case Windows really blocks.
- Windows 10: hiding Pith from screen sharing and screenshots did nothing on Windows 10 and Windows Server 2022 builds, where Windows refused the request for Pith's suggestion windows with `Not enough memory resources are available to process this command (0x80070008)` and Pith logged that it could not hide them. Pith now applies the setting in a way those builds accept.

### Changed

- `pith.log` now says why nothing shows: how many of the five window event hooks were installed, which app Pith started reading, and the reason it skipped an app (it runs with more rights than Pith, its focused control offers no text caret, the focused field could not be read, or the suggestion could not be drawn). Each reason is written once per app, and no line holds anything you typed.

## [0.4.3] - 2026-12-10

### Added

- An experimental macOS build. It reads the text box through the Accessibility API, shows the suggestion in a small overlay window, takes Tab through an event tap and lives in the menu bar. Settings are in `config.toml` only. It has not been tried on a real Mac yet.
- Linux: Pith now runs on Wayland compositors that offer layer-shell and a virtual keyboard and that it can ask for the focused window and bind a key through: sway and Hyprland. The caret comes from AT-SPI plus the focused window's position, the suggestion is a layer-shell surface at the caret, and the accept keys are bound in the compositor only while a suggestion is shown, then handed back to the app if Pith does not act on them. Other Wayland desktops still refuse to start, and the message now names the protocols the compositor lacks. Tested in CI on a headless sway; not yet on a real Hyprland session. See [docs/linux.md](docs/linux.md).
- Linux: Pith now runs on KDE Plasma Wayland. KWin offers layer-shell, so the suggestion is drawn the same way as on sway. The accept keys are registered with KDE's global shortcut service only while a suggestion is shown, and a small KWin script reports the focused window's position. A key Pith does not act on is sent back to the app through the RemoteDesktop portal, which asks once for permission; without it the key is dropped. Tested in CI on a headless KWin 6.3; the portal path and Plasma 5.27 are not. GNOME on Wayland still refuses to start, and the message now says why.

### Fixed

- Windows: the 4-times-a-second background check no longer reads the focused window when no text box is being tracked. In Chrome that read ran all the time and roughly doubled its CPU use, even with nothing focused. Text boxes are still picked up the moment they get focus.
- Windows: the thread choices in Settings are greyed out and ignored while GPU inference is selected, and the screen-sharing switch is now named Hide Pith from screen sharing and screenshots, with a note that it hides Pith's windows too and how to turn it off to include Pith in screenshots. Thanks to CoolNinja2009.

## [0.4.2] - 2026-12-09

### Fixed

- 0.4.1 could switch a PC that has AVX2 to the slower build made for older CPUs, because the check only asked whether the CPU has AVX. Only a CPU that lacks AVX2, FMA or F16C switches now. The switch files were taken off the 0.4.1 release shortly after it came out, so a PC that did not check for updates in that time was not affected. If Pith feels slower than before on a newer PC, install `pith-setup.exe` again.
- Windows: Pith no longer reads the focused window every time the page changes while no text box is focused. In Chrome, a playing video or a moving scrollbar could make Pith look at the window many times a second, and some people saw Chrome freeze briefly. It now looks again only when focus moves, when you type, or while a text box is focused.

## [0.4.1] - 2026-12-09

### Added

- Older Windows PCs with AVX but not AVX2, FMA or F16C (most PCs from before about 2013, such as a Core i7-2600K) can now run the built-in model. Pith installed with `pith-setup.exe` notices such a CPU, fetches a build made for it and restarts by itself, then keeps updating that build. It is slower than the normal build. `pith.exe` and the portable zip still need AVX2 and say to use `pith-setup.exe` on such a CPU.

### Changed

- The welcome window now lists where to turn off other Tab suggestions (Word and Outlook, Gmail, Windows) one per line instead of in one long paragraph.

## [0.4.0] - 2026-12-07

### Added

- Connected sources (Windows). Settings, Memory, Connected sources lets suggestions and replies use your calendar and mail, with the data going straight from the source to this PC. Calendar reads a .ics file or folder, or the secret iCal address of Google Calendar or Outlook on the web (yesterday to two weeks ahead, every 30 minutes). Outlook reads classic Outlook while it is already open (events, and the subject and sender of recent mail, never mail bodies, so no security prompt). Thunderbird reads the end of the Inbox and Sent files in your profile, read-only. Everything is off until you turn it on, goes through the same matching as Recent work, shows a label like `from Calendar: Team sync`, is kept encrypted with your Windows account in `sources.bin` for at most 30 days, is never logged or sent, and is not used while paused or with `remote_url` set. Each source has a switch, a last read time and Forget. The only network use is the one iCal address you paste. Settings: `source_calendar`, `source_outlook`, `source_thunderbird`. See [using-pith.md](docs/using-pith.md).
- Windows: Pith's suggestion, pill and source label are now hidden from screen sharing (Zoom, Meet, Teams), screenshots, the Snipping Tool and screen recordings. You still see them. Setting: `hide_from_capture` (on by default), Hide suggestions from screen sharing and screenshots in Settings, Privacy & data. It applies at once. It needs Windows 10 version 2004 or newer (an older build shows an empty box in a capture and Pith says so once in `pith.log`), and Linux has no equivalent. Settings and the welcome window are not hidden. See [using-pith.md](docs/using-pith.md).
- Windows: press the force-trigger key (Ctrl+Shift+Space) on a short line of shorthand, such as `mtg tmrw 3pm ok?`, and Pith offers it written out in a pill, like a typo fix. Tab replaces the line in one undo step after checking that the selection reads back as your line. A rewrite that adds a number, a day or time word or a name that is not in your line is dropped. Setting: `expand_notes` (on by default), Write out rough notes in Settings, General. See [using-pith.md](docs/using-pith.md).
- Replies written with the force-trigger key in an empty box now also use matching Recent work, About you and Memory, chosen and limited the same way as for normal suggestions, with the same source label. Every privacy switch and blocked app applies.
- Dictation (Windows). Turn on Dictate with my voice in Settings, General, hold the dictation key (Ctrl+Shift+F9 by default, `dictate_key`), speak, and let go: the words are typed at the caret as one paste, so one undo removes them. It runs on this PC with no internet and no account, using the Whisper tiny.en speech model (English only, 44 MB, MIT licence) that Pith downloads once when you turn it on, with the same progress and SHA-256 check as the other models. The microphone is open only while the key is held, the sound is never saved or logged, a Listening label near the caret is hidden from screen capture, A quick tap locks the recording until the next press, Esc cancels, silence and noise are removed before the words are written (with the Earshot voice detector, following the method of Handy), the speech model is freed after `idle_unload_secs`, and it never starts in a password field, a blocked app or while Pith is paused. Settings: `dictation`, `dictate_key`. See [using-pith.md](docs/using-pith.md#dictation).
- Ask (Windows, off by default). Turn on Ask about what is on screen in Settings, Privacy and give it a key in Settings, Shortcuts (`ask`, `ask_key`; Ctrl+Shift+F7 is suggested). The key reads the window in front of you once, opens a small window, and for the question you type it shows up to three places it found in that window, Recent work, About you and Memory, each with a label like `from Chrome: Calendar`, an Open button and a Copy button. It finds the matching sentences with the same word matching as the suggestions and shows them as they are: it does not write an answer and has no Insert button. Never reads password boxes, private windows, blocked apps or terminals, and says `Pith does not read this window.` instead. The window follows the Hide from screen sharing switch. The question, the text and the results are never saved, logged or sent. See [using-pith.md](docs/using-pith.md).
- Flag a different date, time or amount (Windows, off by default; `fact_check`). When a weekday, date, time, amount, percentage or count at the end of what you type differs from what Recent work or Memory says about the same thing (weekdays, dates and times only from Recent work), Pith shows a fix like `Friday → Thursday` with where the other value came from, and Tab applies it like a typo fix. It uses fixed rules, not the model, and stays quiet when unsure (`maybe`, `not`, `moved`, ranges, time zones, two values in one sentence, different years). Names are not checked and it is English only. See [using-pith.md](docs/using-pith.md).
- If Pith crashes, the reason and the place in the code are now written to `pith.log` before it closes. Before, a crash left nothing behind.

### Fixed

- Typo fixes (Windows): when the spell checker took longer than a second to answer, the correction was thrown away and the typo was left alone. A late answer is now used while you have not typed on: the fix shows and the suggestion that started in the meantime is taken back. The checker is also warmed up better, for each language the first time it is used, and a check slower than 0.3 seconds is noted in `pith.log` (never with your words).
- Typo fixes (Windows): a word that arrived with its space in one go, such as `te` becoming `teh ` after a slow read, is now checked. Before, only a single added space counted.
- Suggest now (Windows): one failed read of the text box no longer makes the key press do nothing. Pith tries the read up to three times before giving up, as it already did while you type.
- Typo fixes (Windows): a word you typed past or could not be replaced is offered again after 30 minutes or in another app. Before, it was ignored until Pith restarted. A word you dismissed with Esc stays dismissed until Pith restarts.
- The fact-check flag (Windows) no longer fires in the middle of a number. Typing `$1` and then a comma next to a source that says `$1,500`, `$12.` next to `$12.50`, `$5 ` next to `$5 million`, or `Rs 1,` next to `Rs 1,50,000` now waits. Before, it offered a fix for the half-typed number and then remembered that as turned down.
- Ask (Windows) no longer searches from a window it will not read. In a password window, a blocked app or a private window it now shows `Pith does not read or search from this window.` and nothing from Recent work, About you or Memory. Before, it still showed those places.
- Ask (Windows): pressing the Ask key while the window is open now closes it and reads the window in front again. Before, it only brought the old window forward with the old text. Enter on the Open or Copy button now presses that button instead of searching again. Excerpts show up to three lines and end in `...` when cut. Pressing the key and getting no window now says why. Turning Ask on suggests Ctrl+Shift+F7 (a key you set yourself is kept), and Pith says when another program already uses the Ask key. Locking the screen closes the Ask window and drops a dictation that is starting. Screen readers can read the status, each result and the buttons, which are named like `Open 1: from Chrome: Calendar`, and the question box has a name.
- Dictation (Windows): noise such as fan hum, clicks or a quiet room no longer gets written as `Thank you.` or `you`. The speech model's no-speech check was reading the wrong step. Turning dictation off while it is writing now throws the words away instead of pasting them, and pausing Pith says so instead of blaming the text box. The microphone no longer opens in a password box or a blocked app. Tags such as `(music)` or `(laughs)` are no longer written.
- Connected sources (Windows): a calendar event with a time zone, such as a daily 09:00 Los Angeles meeting, now shows at the right time on your PC, and keeps that Los Angeles time when either country changes its clocks. Before, the zone was ignored and the time was read as your own. The zone rules come from the calendar file itself. An event whose zone the file does not describe is skipped, not guessed.
- Connected sources (Windows): events in the next two weeks that fall after a clock change (summer time) are no longer an hour off. Times written in UTC and times from Outlook now use the clock offset of the event's own day, not today's.
- Calendar link (Windows): changing or clearing the link now removes the old link's events at once, and a read of the old link that finishes late is thrown away. Before, the old events stayed in use until the new link was read, or for ever after you cleared the link.
- Calendar link (Windows): when the calendar has not changed since the last read, Pith still moves the two-week window forward each new day, so new events show up. Before, it kept the first day's events until the calendar itself changed.
- Outlook (Windows): if Outlook is frozen or waiting behind a dialog, Pith now gives up after 90 seconds, says so, and tries again later. Before, one stuck read stopped Outlook from being read again until Pith restarted.
- Thunderbird (Windows): an HTML mail whose HTML part comes right before the closing marker is now read. Before, its text came out empty.
- Calendar notes: a plain-text description such as `Budget <5k per team` keeps all of its text, and `&amp;lt;` now reads as `&lt;`. Before, text after a `<` was cut, and `&amp;lt;` was decoded twice.
- The welcome window (Windows) now works from the keyboard. Tab and Shift+Tab move between the practice box and the Done or Retry button (Tab still keeps the suggestion while one shows, and no longer types a tab character into the box), Enter presses the button, and Esc outside the practice box closes the window. Before, the button could only be reached with the mouse.
- Closing the welcome window (Windows) now counts as having seen it. Before, it came back on every start until you pressed Done. If the model is not ready yet when you close it, Pith says so and points to Settings, Model, where the progress and Retry are.
- Starting a model download no longer deletes other files in the models folder. Before, it removed the saved part of every other model's half-finished download, which the docs say are kept, and any other `.gguf.<something>.part` file you had put in a folder you chose.
- A network error while a new model downloads (Windows) no longer switches you back to the old model and saves that. Pith stays on the model you picked, shows the error with Retry, and keeps trying. It still goes back to the old model, with a notice, when the new one cannot work: a model file that cannot be loaded (not enough memory, a damaged file) or a PC that is too old for it.
- Delete model and data (Windows) now stops a running speech or meaning-search download and waits for it to let go of its file before deleting. Before, it could say a file was in use, or leave a half-downloaded file behind.
- Turning Dictate with my voice off and on again quickly (Windows) no longer starts a second download on the same half-finished file, which could leave a damaged speech model. The new download starts after the old one has stopped. Turning meaning search off and on again is handled the same way.
- A damaged model download (Windows), such as a checksum mismatch, a file of the wrong size or a refused request, no longer switches you back to the old model. Pith stays on the model you picked, deletes the bad part, shows the error and offers Retry, which downloads the file again. It still goes back, with a notice, only when the model file cannot be loaded.
- Closing the welcome window (Windows) while the model has failed now says that Pith could not get its model ready and points to Settings, Model, Retry. Before, it said the model was still being prepared.
- Cancelling a model download that has not started (Windows) no longer creates the models folder or contacts Hugging Face. Before, the cancel was only noticed after the request was sent.
- Your sign-offs (Windows): Pith no longer counts a sign-off typed in a private window (InPrivate, Incognito, Sign in) or next to something that looks like a secret toward the notice that offers to remember it. Before, those messages counted like any other.
- Tab with the Phrase setting now stops after a number followed by a period when a capital letter comes next, so ` see you at 5. Thanks for the update, bye` stops at `5.`, and after `ms`, `vs` and `mt` (` took 5 ms. Then we left` stops at `5 ms.`). A number and a period followed by a lowercase letter or a digit still goes on (`1. buy milk`, `3.5. ok`). A date like `am 3. Mai` now stops at `3.`, because no language list is used to tell it from the end of a sentence. `Ms.`, `St.` and `Mt.` with a capital letter after them (`Ms. Patel`, `St. Louis`), `Dr.`, `Mr.`, `Mrs.` and `Prof.` still go on.
- A sentence that ends in `ms.`, `st.`, `mt.` or `vs.` (`It took 5 ms.`, `on Main St.`) now counts as finished, so Pith no longer treats the next word as the middle of that sentence. Before, these were read as titles like `Dr.`.
- Written-out notes (Windows) no longer accept a wrong word for a shorthand word. `mon` can only become `Monday` and `fri` only `Friday`, so `resched to mon?` written as `reschedule to this month?` and `thx will send by fri` written as `send it by my friend` are dropped. Before, any word that contained the letters of the shorthand in order was accepted.
- Written-out notes (Windows) now accept contractions such as `I'll`, `we'll`, `I'm` and `don't`. Before, `thx, will do eod` written as `Thanks, I'll do it by EOD` was dropped because `I'll` was read as the word `ill`.
- Your style no longer learns from private windows or secrets. A sentence finished in an InPrivate, Incognito, Sign in or Log in window, or one that looks like a password, key or link, is not kept in your style file, the same rule Memory already follows.
- Typo fixes and written-out notes now work in boxes that keep a no-break space at the end of the line (Chrome, Edge, Teams). Before, the fix did nothing and Pith remembered the word as refused for good. A fix that cannot find your text now just does nothing, and the word stays offered.
- Pressing the force-trigger key on a line with acronyms, such as `fix the CSS and JS bugs` or `Send my CV to HR`, no longer treats it as shorthand. A line needs a real abbreviation (`pls`, `btw`, `3pm`) to be written out. When a written-out line is thrown away, Pith now gives you a normal suggestion instead of nothing.
- A written-out note is dropped when it changes what you meant: a word of yours that is missing, or a word that is not yours and not just a small linking word. `btw deploy is done, lmk if u r free` is no longer turned into text that adds `Let me know if you want any changes`.
- A suggestion at the end of a line no longer draws over the text of the next line. When more text follows below, it shows in the small pill under the caret.
- Tab no longer stops after `Dr.`, `Mr.`, `St.`, `vs.`, `etc.` or an initial like `J.`. A period now ends the phrase only when the next word starts a new sentence.
- Forget my style now clears the style kept in memory even when Windows cannot delete a file, and says so.
- The crash line in `pith.log` shows where Pith crashed and keeps the crash message only when it is fixed text, so what you typed can no longer end up in the log.
- Settings file (config.toml): one wrong value or typo no longer throws away the whole file. Before, Pith ran on defaults, so your blocked apps and Memory skip lists were ignored and Pith could read text in apps you had blocked. Now each setting is read on its own, a bad one falls back to its default and is named in Settings, Home and in the diagnostics. If a privacy list (blocked apps, Memory skip lists) is the bad one, or the file cannot be read at all, Pith pauses instead of guessing. Pith never writes defaults over your file. Settings, Home has Open file and Reset: Reset keeps the old file as a `.bad` copy and takes out only the settings Pith could not read.
- Settings: when a change could not be saved to config.toml it is now shown in Settings and the status line. Before, the change worked until you quit Pith and then silently came back. A bad line elsewhere in the file no longer blocks saving other settings, and the bad line is left as it was.
- Memory and Connected sources (Windows): items older than 30 days are no longer used in suggestions, listed in Settings, counted or exported while Pith is running. Before, the 30-day limit was applied only when the file was opened or written to. They are also removed from the file on a timer.
- Forget, turning a source off and Delete model and data now remove every copy of the data, including the `.tmp` file a crash can leave behind and the `.bad` copies of a damaged file. A `.bad` copy is deleted on its own after 30 days. This covers Memory, Connected sources, About you and Your style.
- A damaged store file (memory, sources, About you, Your style, stats) is now set aside under a new name every time, so a second failure no longer overwrites the first `.bad` copy, and `pith.log` says why (never any of your text). If Windows data protection is only unavailable for a moment, the file is left alone and tried again later instead of being set aside. Files are now flushed to disk before they replace the old one, so a power cut cannot leave an empty file.
- Windows: logging off, restarting or shutting down now saves Memory, stats and Connected sources first. Before, whatever was gathered in the last two minutes was lost.
- Windows: Settings and the welcome window are now hidden from screen sharing and screenshots too, following the same switch (`hide_from_capture`). They show saved Memory sentences, About you, Your style samples and the practice text.
- Settings (Windows): the mouse wheel now scrolls the page when the pointer is over a text box (the Search box on Memory, Your facts and Pasted memories on About). The box used to take the wheel and do nothing with it.
- Teams (Windows): new Teams (`ms-teams`) and classic Teams (`teams`) are now one app. Before, the Apps and Memory pages could show Teams twice, and a switch you turned off for one did nothing for the other. A settings file that lists both keeps working: the page shows one row, and turning it back on clears both names. The auto-pause counter is shared too.
- Memory (Windows): sentences typed in Teams are now saved. Teams types a space as a no-break space until the next letter, so Pith lost track of what you were writing and never saw a finished sentence. Pith now reads a no-break space as a normal space. A box that shows a hint such as "Type a message" no longer costs you the first sentence either: that sentence is saved too.
- An empty message box in a Chrome-based app (Slack, Teams, Discord) no longer takes the font size of the button next to it. With no text yet, Pith now looks only inside the box.
- Accepting a suggestion in Slack, Chrome and Edge, then pressing Ctrl+Z, now takes back the whole suggestion in one press. Before, the space in front of it stayed behind, because Pith typed that space and pasted the rest. Pith now does that only in Teams, which removes a space from the start of pasted text, so there Ctrl+Z still takes two presses.
- Accepting a suggestion no longer pastes into the wrong place (Windows). If you accept with Ctrl+Right, keep Ctrl held and switch window or tab with Ctrl+Tab, the text used to land in the new window or tab. Pith now drops the paste when the window or the box in focus changed before it could send it. Dictation output follows the same rule.
- A busy app (Word, an Electron app, a remote desktop) no longer pastes your old clipboard instead of the suggestion (Windows). Pith now hands over the text only when the app asks for it, and puts your old clipboard back after the app has read it.
- Something you copy while Pith waits for you to let go of the keys is no longer lost (Windows). Pith now saves your clipboard only after the keys are up.
- Pith no longer empties a clipboard it cannot save (Windows). Before, a clipboard holding only formats Pith could not copy was replaced and then restored as empty. Now the paste is skipped and your clipboard stays as it was. A copied picture or drawing in the enhanced metafile format is now saved and restored as well.
- The Suggest now key (Ctrl+Shift+Space) now reaches the app when Pith has nothing to do (Windows). Before, it was always swallowed, even with no text box, in a password box or in a blocked app, which broke the same shortcut in VS Code and IntelliJ.
- Locking the PC or disconnecting a remote desktop now also hides the suggestion and lets go of the Tab and Esc keys (Windows). Before, it only cleared recent work.
- The suggestion font size is now right for apps that do not scale with the screen on a second monitor with a different zoom (Windows).
- If another program already uses the dictation key, Settings now says so and Pith shows one notice (Windows). Before, Settings said Dictation is on while the key did nothing.
- Pasting (Windows): a clipboard manager, remote desktop or virtual machine tool that reads the clipboard right after Pith no longer makes Pith give the old clipboard back too early. Before, a slow app could then paste your old clipboard instead of the text Pith inserted. Pith now waits for the app you are pasting into.
- Pasting (Windows): something you copy while Pith waits to paste the next suggestion is no longer replaced by your older clipboard, and Pith never gives the old clipboard back over a clipboard another program has written.
- Pasting (Windows): when Pith cannot offer its text to the clipboard, it now puts your old clipboard back. Before, the clipboard could be left empty.
- Pasting (Windows): while Pith waits for the clipboard to be free, other programs that clear the clipboard are no longer frozen for up to half a second.
- Settings (Windows): turning the screen-sharing switch on or off inside Settings now hides or shows the Settings window at once. Before, the window kept its old setting until you closed and reopened it.
- Logging off, restarting or shutting down (Windows) now saves Memory and stats even while a Forget or Delete confirmation box is open. Before, that save was lost.
- The tray menu (Windows) now shows only the app name in the Forget item, such as `from Teams`, while hiding from screen sharing is on, because a menu cannot be hidden from a capture. Before, it showed the window title too, such as `from Teams: Chat`.
- Settings file: a config.toml saved as UTF-16 (the default of Windows PowerShell 5.1 when you write a file with `>` or `Out-File`) now loads. A byte that is not valid text no longer stops the file from loading. Before, Pith paused with "could not be read" and Reset could not fix it.
- Reset settings no longer leaves a new `.bad` copy each time it fails. When the file is read-only or locked, Reset now says so and changes nothing, and the `.bad` copy is only kept once the new file is written. A `.bad` copy of config.toml is deleted after 30 days like the other stores.
- Reset settings no longer deletes a bad privacy list. Every text item of `blocked_apps`, `memory_skip_apps` and `memory_unused_apps` is kept. If an item could not be kept, Pith stays paused and names the list to add again. Before, the list was removed and Pith resumed with those apps no longer blocked.
- Settings file: two settings that are only valid together, such as `max_tokens` with `context_tokens`, or `accept_keys` with `accept_word_keys`, are now both kept when another line is wrong. Before, each was checked alone against the defaults and dropped.
- A damaged store file set aside as `.bad` now keeps its full 30 days. Before, a file last written more than 30 days ago was deleted again within 30 seconds. A copy dated in the future is dated now.
- Memory, Connected sources and About you (Windows): if a store cannot be opened (Windows data protection busy, file in use), Pith now tries again every few seconds instead of leaving it off until you restart. Forget all, Forget about me and changing or forgetting a calendar now delete the files even then. Before, the file survived and came back at the next start.
- Memory and Connected sources: an entry dated more than a day in the future is no longer kept for ever. It is dropped like an old one. Outlook mail is now limited to the last 14 days up to tomorrow, like Thunderbird.
- Saving About you no longer deletes the `.bad` safety copy of a damaged file, and a read of a source that finds nothing no longer deletes it either. Copies are removed by Forget, by Delete model and data, and after 30 days.
- Connected sources (Windows): a read that finds no items now shows `0 items, read just now`. Before, the list said "Waiting for the first read" for ever. A read that never returns is given up after 10 minutes and the source is read again. Before, the source stayed off until Pith restarted.
- Calendar: an event at a time that does not exist because the clocks went forward (02:30 on the spring change in New York) now uses the clock from before the change, so it is 03:30 summer time. Before, it was an hour early.
- Calendar: a repeating event that ends on the last weekday of the month (`BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1`) or another position in the month or year now shows on the right days. A repeating event with a rule Pith cannot read (hourly, `BYHOUR`, a numbered weekday in a weekly rule) is now skipped. Before, it showed once on its first date, which was wrong. A time zone rule with `BYHOUR` is no longer dropped. The two-week window now ends at the end of a day.
- Thunderbird (Windows): a mail with a boundary that starts like another one (`bound2` inside `bound`) or text such as `--boundary=3` in a line is now read whole. Before, the text was cut at the first `--bound`.

## [0.3.5] - 2026-12-07

### Added

- Memory (Windows). Each app on the Memory page now has two switches. Remember from this app is what Remove did before: turn it off to forget what was saved from that app and stop saving more. Use memory in this app is new: turn it off and suggestions in that app use no saved text, while Pith keeps saving from it and other apps can still use what it saved. Setting: `memory_unused_apps`. A settings file without it loads as before. See [using-pith.md](docs/using-pith.md).
- Memory (Windows). Export on the Memory page saves every item (text, wrote or saw, app, window title and time in UTC) to a JSON file you choose with the Windows Save dialog. Nothing is written if you cancel. The file is plain text and is not encrypted, and the page and the Save dialog say so.
- The tray menu has Forget where the last suggestion came from, a menu that is grey until a suggestion showed a label for something Memory remembered, and for 5 minutes after. It shows that label and offers Forget this item (the same as Delete on the Memory page) and Forget everything from the app and stop remembering it (the same as turning off Remember from this app on the Memory page). The label is not clickable, so Pith still never takes the keyboard from the box you are typing in. Labels from Recent work and About you have nothing to forget there.

### Changed

- Pause memory in the tray menu now asks how long: 30 minutes, an hour, until tomorrow or until you resume. The pause ends by itself, with no need to restart Pith. While it lasts the tray reads `Memory paused until 14:35 — Resume`, and Resume starts Memory again at once. Pausing memory still stops saving and using it, does not pause suggestions, and ends when you quit Pith. See [using-pith.md](docs/using-pith.md).
- Memory (Windows). The Remove and Allow buttons on the Memory page are now the Remember from this app switch. An app you turned off stays in the list so you can turn it back on.
- The source label and the Memory page show an app by its everyday name: `from Teams: Chat | Priya` instead of `from ms-teams: Chat | Priya`, and Word, Excel, PowerPoint, Outlook, Chrome, Edge, Firefox, Discord, Slack, Notepad and File Explorer in the same way. An app that is not on the list keeps its file name with a capital first letter. Search on the Memory page finds an item by either name. What is saved and what the switches change are not affected.
- The tray menu, the Home page, the Apps page, the Your style page and the app picker show an app by its everyday name too: `Turn off in Teams` instead of `Turn off in ms-teams`. Only the words change. The settings file and the choices you make still use the program name.

### Fixed

- Teams: accepting a suggestion no longer drops the space before it. Teams removes a leading space from pasted text, so Pith now types any leading spaces as keys and pastes the rest ([#64](https://github.com/kunalgoesbyken/pith/issues/64)).
- Slack, Teams, Discord and other apps built on Chrome: Ctrl+Right now keeps one word. Pith read past the end of the message box into the buttons below it, decided there was more text after the caret and let the key move the caret instead. For the same reason the text before a short message included button labels such as Bold and Italic, which went to the model as if you had typed them. Pith now reads only the text inside the box you are typing in.

## [0.3.4] - 2026-12-06

### Added

- Portable copy: if a folder named `data` sits next to `pith.exe`, Pith keeps `config.toml`, the models, `pith.log` and every other file in it, and does not add the Start menu shortcut (on Linux it does not write the start-at-login entry either). Delete model and data empties that folder but keeps `config.toml`. The copy installed by `pith-setup.exe` ignores a `data` folder, because each update replaces its program folder. Without that folder nothing changes. See docs/config.md.
- New `models_dir` setting for the folder the built-in models are downloaded to and read from. An absolute path is used as it is, a relative path is relative to the folder that holds `config.toml`, and an empty value means the default folder. Models already downloaded are not moved. The download, the downloaded and partly downloaded lists, Delete and the Model page all use the same folder.
- Settings, Model has a Models folder row with Change (a folder picker) and Open, and a Use your own model file row with Choose file. When you use your own file the row shows its name, Choose file picks another one, and Use the built-in models goes back to the list. If the file cannot be loaded its error shows in that row.
- Copy diagnostics shows only the last folder name of `models_dir`, like it does for `model_path`.
- Each model in Settings, Model shows Speed and Accuracy as four bars and a word (Very slow to Very fast, Most mistakes to Fewest mistakes), with a note under the list on what they mean. They come from the same typing test run for every model on one test PC; see docs/benchmarks.md.
- `typing_bench` takes a model id (`typing_bench qwen3.5-2b`) and downloads that model, and a manual `Model bench` workflow runs it for every model.

### Changed

- Settings, Model lists four models instead of eight: Granite 4.0 350M, Qwen3 0.6B, Qwen3 1.7B and Qwen3.5 2B. SmolLM2 360M, LFM2.5 350M, LFM2.5 1.2B and Qwen3.5 0.8B are gone, because in the same typing test a kept model was faster and about as good or better (see docs/benchmarks.md). A settings file that names one of them still loads: `small` and `lfm2.5-350m` become `granite4-350m`, `lfm2.5-1.2b` becomes `standard` and `qwen3.5-0.8b` becomes `large`, and Pith downloads that model if it is not there yet. Files of the removed models stay in the models folder until you delete them (Settings, Model, Models folder, Open) or choose Delete model and data.
- Pith now recommends Granite 4.0 350M where it used to recommend SmolLM2 360M, with the same memory and core limits.
- Settings redraws a whole page about two and a half times faster (about 5 to 8 ms instead of 11 to 26 ms), because the buttons, toggles and other controls are now drawn in the same drawing pass as the page instead of one pass each.

### Fixed

- Clicking a switch below the fold no longer leaves the page drawn at its old scroll position with only that switch redrawn.
- Restarting to finish an update from the tray now keeps the options Pith was started with, such as `--model` or `--threads`, instead of starting with none of them.
- Uninstalling the copy installed by `pith-setup.exe` no longer turns off Start with Windows for another copy of Pith, such as the portable zip, when that copy is the one set to start.
- The Scoop package no longer adds a second Start menu entry next to the one Pith adds itself.
- docs/uninstall.md now covers Scoop and winget, a portable copy's `data` folder and a Models folder you picked.

## [0.3.3] - 2026-12-04

### Added

- Settings, Model is now a list of ready-made models: SmolLM2 360M, Qwen3 0.6B and Qwen3 1.7B as before, plus Qwen3.5 0.8B and 2B, LFM2.5 350M and 1.2B, and Granite 4.0 350M. Each row shows the name, who made it, a line on what it suits, the download size and the memory it needs, and whether it is in use, downloaded (Use, Delete) or not downloaded yet (Download and use). The model recommended for your PC is still marked and is still picked from the same three as before. Downloads use the same resumable, checksum-checked download as the first run, and the progress or the error shows in the row of the model you picked. You cannot delete the model in use. A model that was only partly downloaded (for example after you picked another model while it downloaded) shows Delete as well, which removes the part that was saved. Delete model and data still removes every model and every half-finished download. Liquid AI's LFM models use the LFM Open License.
- New `model` values in `config.toml`: `qwen3.5-0.8b`, `lfm2.5-350m`, `granite4-350m`, `lfm2.5-1.2b` and `qwen3.5-2b`. `small`, `standard` and `large` mean what they did.
- The scrollbar in Settings can now be dragged on every page that scrolls. It turns darker when the pointer is on it, also after you scroll with the wheel or the keyboard, and darker still while you hold it. Pressing it never moves the page until you move the mouse. Clicking the track above or below the thumb moves one page up or down.
- `flicker` workflow: the live probe can flood the real Settings window with wheel messages 6 ms apart, press and release a switch, and resize it, and it counts the frames that show the native button grey.
- `flicker` probe: scenarios for the Model page (idle, scroll, hover, switch, download, delete).

### Changed

- Settings has one orange accent (the logo's orange) for switches, sliders, the sidebar tick and focus rings, tinted hover and selected fills, rounder evenly sized controls, and a card around the ghost-text sample. Hover, switch and selection changes fade over 120 to 160 ms; motion is off when Windows animations are off and in high contrast.
- Arrow keys choose a radio they move onto, and Tab stops once per group of choices.
- Picking another model while one is still downloading stops that download. The part that was saved is kept, so picking the model again carries on from there. Downloading in the background carries on when you change pages or close Settings.
- When only the text of a row changes, such as the download progress, the Settings window repaints just that row instead of the whole page.

### Fixed

- Picking a model and then watching it fail to download or start now puts Pith back on the model it was using, with a notice saying so, instead of leaving it with no model. This applies when the earlier model is still on disk.
- On the Model page, picking, downloading, finishing, cancelling or deleting a model no longer makes the page twitch. The status of the model now shows inside its own row instead of in a line added above the list, so the other rows no longer move down and back. A row keeps its height and its buttons keep their place while the state changes, and the buttons are no longer rebuilt on every change.
- Dragging the Settings scrollbar while the page changes height no longer makes the page jump.
- Deleting a model whose download was just cancelled can no longer bring a half-finished file back, or finish a model that was deleted, when the download was still stopping.
- The first-run window now repaints only the status and the progress bar on each download tick, instead of the whole window.
- LFM2.5 350M is now downloaded from Liquid AI's own Hugging Face page, not a copy by another account.
- Delete model and data now stops a model download that is still running before it deletes the files. Before, the half-finished file could still be open and was left behind.
- The Settings window no longer shows its switches, sidebar items and choices in the plain Windows style for a moment when you click, scroll or resize. Those controls were drawn by Windows itself on every press, focus change and state change, outside Pith's own drawing. They are now drawn only by Pith. Screen readers still hear them as check boxes and radio buttons with their state, and the arrow keys still move inside a group of choices.
- Scrolling a page now only moves its controls. It used to also set the text of every moved control again.
- The Settings window no longer shows half-drawn frames. When you opened a page, its text could appear a frame before its buttons, and a sidebar item could go blank for a frame while its colour changed. The window now draws every control in the same pass as the page, so each frame it shows is complete.
- A sidebar item you click goes straight to its selected colour. It used to darken on press, lighten on release, then fade in again.
- When Settings moves focus by itself, for example after a button goes away, it can no longer open another page.

## [0.3.2] - 2026-12-01

### Fixed

- The Settings window no longer blinks when it repaints. The background was cleared a moment before the page was drawn again, so on a slow or busy PC the page and the buttons went blank for a frame at every repaint, and a paint that failed left the window bare. The page is now drawn over the old picture, a failed paint fills the window with the page colour and writes a line to `pith.log`, and a change in Pith (a new count, a new app in front) only redraws the controls that changed instead of the whole window.

### Added

- `flicker` workflow, live mode: runs the real `pith.exe` on a runner, hovers, clicks and scrolls its Settings window with real mouse input, types in Notepad, samples the screen of the window and logs the process GDI, USER and handle counts every second.

## [0.3.1] - 2026-12-01

### Fixed

- Pith 0.3.0 for Windows closed a moment after it started, on every PC, whether you installed it with `pith-setup.exe` or ran `pith.exe`. The update check was given an empty GitHub address and stopped the program. Pith now has the address, and if it is ever bad, updates switch off and Pith keeps running.
- The Settings and welcome windows no longer flash white (or black after you restore a minimised window) and then fill in piece by piece when they open. The background is painted straight away and the controls are drawn with the software renderer, which is several times faster on a slow or busy PC.

### Added

- `flicker` workflow: run `Flicker` by hand in GitHub Actions to open the real Settings and welcome windows on a runner, drive them, and count white or blank frames of the composited window. It writes a table and the worst frames as an artifact.

### Changed

- A release is no longer published unless the built `pith.exe`, and a copy installed from `pith-setup.exe`, are still running 15 seconds after they start. The `Install test` workflow installs a published release on a clean Windows machine and checks it end to end.

## [0.3.0] - 2026-12-01

### Added

- Automatic updates (Windows installer). `pith-setup.exe` installs Pith for your account without admin rights. An installed Pith downloads each new version in the background and applies it the next time you start Pith, or when you choose Update ready — restart Pith in the tray menu. It never restarts by itself, so it does not interrupt your typing. It uses [Velopack](https://velopack.io) and the release files on GitHub, with delta packages once there are two Velopack releases. `pith.exe`, the zip, Scoop and winget copies are unchanged and only show a notice. The files are not code-signed yet. See [using-pith.md](docs/using-pith.md) and [uninstall.md](docs/uninstall.md).
- The `Velopack` workflow packs the installer on every pull request that touches packaging and uploads it as an artifact without publishing anything.
- The first-run download shows how far it is and how long is left, for example "Downloading the model: 120 of 271 MB, about 40 s left". The welcome window, the tray menu and the tray tooltip all show it, and the numbers update about four times a second at most.
- A download that stops (no internet, a dropped connection, a restart) continues where it stopped the next time instead of starting again.
- When the model is downloaded and checked, a notice says Pith is ready.
- A failed start shows a plain reason (no internet, no disk space, damaged file) and a Retry button in the welcome window and a Retry item in the tray menu, on Windows and Linux.
- Recent work (Windows). Turn on Use what I worked on recently in Settings, Privacy and Pith remembers text from the windows you looked at in the last 45 minutes. A suggestion can then use a date, a price or a name from another window, and a small label under it says where it came from (`from chrome: Calendar`). It is off by default, kept in memory only, never saved, and forgotten when you pause Pith, lock your PC or quit. It never reads password boxes, sign-in pages, private windows, password managers or apps you turned Pith off in. Setting: `recent_work`. See [using-pith.md](docs/using-pith.md).
- `typing_bench` takes `recent=on|off|noise` and `recall=true` to measure recent work on its own replay samples.
- About you (Windows). Turn on Use what Pith knows about me in Settings, About you and Pith can use a short list of facts that you own: your name, role and company, people you write to, lines like `I live in Bengaluru`. Type them, or paste what ChatGPT or Claude list as their memories and approve each line before it is saved. A fact is used only when it matches what you are writing, and the label `from About you` says so. A line like `Sign-off: Thanks, Kunal` makes the name come after a closing such as `Thanks,`. If you end three messages with the same closing and name, Settings and a tray notice offer to keep it (Keep or Not now). It is off by default, encrypted with your Windows account in `about.bin`, never sent, never in the log, and Forget all removes it. Setting: `about_you`. See [using-pith.md](docs/using-pith.md).
- Memory (Windows). Turn on Remember what I write and work on in Settings, Memory and Pith keeps sentences you typed and short notes from windows you used for 30 days, each with its app, window title and time. A suggestion can use something from last week, and a label says where it came from (`from Outlook: Re: Q3 offsite`). It is off by default, encrypted with your Windows account in `memory.bin` (other programs running as you could still read it), never sent, and capped at 2,000 items and 512 KB. The Memory page lists the apps it remembers from (Remove forgets an app), searches what is saved, deletes one item or everything, and Pause memory is in the tray menu. Nothing is kept from password boxes, sign-in pages, private windows, password managers, blocked apps, links, email addresses, numbers of more than two digits or lines with the word password. Setting: `long_memory`. See [using-pith.md](docs/using-pith.md).
- Search by meaning (Windows, off by default). With Memory on, turn on Search by meaning on the Memory page to also find notes that mean the same with different words. It downloads a 31 MB model once (`minishlab/blink-8M`), with progress, checksum and resume. Setting: `memory_meaning`.
- `typing_bench` takes `memory=off|words|meaning`, `earlier=true`, `memory_model=<folder>`, `fill=<items>` and `probe=true` to measure Memory on its own replay samples, including Hindi and noise samples.
- `ui_shots` workflow: run `UI shots` by hand in GitHub Actions to render every settings page, the welcome window, the overlay (with the source chip) and the control states, light and dark, at 96, 144 and 192 DPI, as a downloadable artifact. Nothing opens on your desktop.
- `typing_bench` takes `about=on|off|always` and `facts=true` to measure About you on its own replay samples.
- `typing_bench` prints how often the first word is right for suggestions at a word start, right after a finished word and in the middle of a word, and with `sweep=true` the same for a range of `min_first_word_logprob` values. A stricter word-start gate was measured and did not help enough to change the defaults; see [benchmarks.md](docs/benchmarks.md).
- Tab keeps the next phrase instead of the whole suggestion: up to the next comma, semicolon, colon, full stop or similar mark in any script, never inside a word, a number such as `3.5`, a link or `e.g.`. The rest stays in grey for the next Tab. `tab_accepts = "all"`, or Tab keeps in Settings, General, brings back keeping everything. Shift+Tab, Ctrl+Right and Esc work as before.
- Writing a reply: in an empty box, or one with under 12 characters, with a message to answer nearby, the force-trigger key writes a reply of up to three sentences, kept whole with Tab. It stops at a full stop and takes up to `reply_max_tokens` (80). Typing and the speed of normal suggestions are not touched.

- Pith stays quiet while another tool, such as Gmail Smart Compose or Outlook on the web (new Outlook too) in Chrome and Edge, shows a grey full stop, question mark or similar closing mark after the cursor, so you never see two ghosts and Tab is never fought over. Longer grey text after the cursor was already skipped as text after the cursor. The tray reads `Skipped: another tool is suggesting` for the closing mark, and Pith suggests again as soon as it is gone. It compares the colour of the closing mark with the text before the cursor, so it works on Windows only for now; on Linux, and for a tool whose text does not show up in UI Automation, turn the other tool off as before. The real-app matrix has two new Chrome and Edge rows with a copy of the Smart Compose structure.
- Match the person I write to (Settings, Privacy & data; `people_memory`, experimental, off by default): when a Slack or Discord direct message, a Teams chat or a greeting like "Hi Priya," shows who you are writing to, Pith uses the sentences you wrote to that person as its style examples. Settings has a People list with a Forget button for each. On the replay it did not save more keystrokes; see [benchmarks.md](docs/benchmarks.md).
- `typing_bench` takes `tone=true` and `people=true|false` to replay two recipients with different tones and a control.

### Changed

- Check for updates is now on by default (`check_updates`, Settings, General, now "Check for updates daily"). Pith asks GitHub when it starts and then once a day, instead of once a week and only if you turned it on. It sends no text and no identifier, and only the installer copy downloads anything. Switch it off in Settings, General or with `check_updates = false`; a value you already saved is kept. See [privacy.md](docs/privacy.md).
- After you update, Tab keeps the next phrase instead of the whole suggestion. To keep everything as before, choose Everything under Tab keeps in Settings, General, or set `tab_accepts = "all"` in `config.toml`. Shift+Tab, Ctrl+Right and Esc are unchanged.
- When a kept phrase cannot be pasted (the clipboard was busy or changed, or the app did not take the paste), Pith hides what was left of the suggestion instead of inserting it out of order on the next Tab. While a kept phrase is still landing, the rest of the suggestion shows in a pill below the caret and moves back inline once the text is in.
- While the last bytes are checked, the welcome window reads "Checking the download" instead of jumping straight to "Loading the model".
- Every settings page and the welcome window got a polish pass. Wording is shorter and plainer (no more dots between phrases, no repeated page titles, captions of at most three lines), the same thing has the same name everywhere (Home says Shortcuts like the page does), the ghost text slider shows a percent, a long status on Home wraps instead of being cut off, a failed start tells you to press Retry and what to check, the Change button lines up with the column edge, the fields on About you have even spacing, and the bars in the last 14 days chart are easier to see.
- The Settings sidebar shows the word Pith next to the mark. The empty boxes in About you show example lines in grey.
- About you lists each saved fact under Forget with its own Forget button, so you can remove one line without touching the rest. It saves through the same path as Save, so a line is never lost by accident.
- Button outlines are darker, at least 3 to 1 against the page in light and dark, so buttons are easier to see.
- The welcome window is shorter and fits on a 1366 by 768 screen at 100%, 150% and 200% scale without scrolling.
- The Pith program icon (the exe) uses the cream mark, so Pith is easier to see on a dark taskbar and in dark Explorer.

### Fixed

- Windows: a click on a Settings button, such as Save, Forget, Review or Change, is now handled after the button has finished its own click, so Settings no longer rebuilds the page under a button that is still working. This removes a rare crash (access violation) seen in the Windows tests, and the same click path in the app.

## [0.2.0] - 2026-11-30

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
- A new landing page, with screen recordings of Pith in Gmail and Notepad.
- Linux downloads: an AppImage and a `.deb` next to the tarball. Their names carry no version, so `releases/latest/download/pith-x86_64.AppImage` and `releases/latest/download/pith_amd64.deb` always point at the newest release.
- A one-line Linux install that needs no sudo: `curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh`. It checks the tarball against `SHA256SUMS` first, installs to `~/.local/bin` and adds a menu entry. Running it again updates Pith, and `--uninstall` removes it.
- A Scoop bucket in this repository: `scoop bucket add pith https://github.com/kunalgoesbyken/pith`.
- The first-run window shows when the model is ready and lists your keys, with a tick when each one works in the practice box.
- An optional key to turn Pith on and off everywhere, a key that sends Tab through, and "Turn off in this app for 15 min" in the tray.
- An optional weekly update check, off by default. It only tells you; it installs nothing.
- Copy diagnostics in Settings, or `pith --diagnostics` on Linux. It copies the version, system, model, settings and the last 50 log lines, with paths and quoted text removed.
- Each release opens with a download table for every system.
- New docs: troubleshooting, uninstall, verifying a download, and the code signing policy.

### Fixed

- The window title no longer leaks into suggestions. Notepad names each tab after the first line of the document, so Pith could suggest "- Notepad". The title is now cut at the first " - " or " | " and left out when it repeats what you typed.
- Pith no longer ends with exit code 2170. It releases its drawing resources before it exits.
- The privacy lines in the README and on the site now match what Pith does.
- An AppImage opens on double-click, and starting it at login records the AppImage path instead of a temporary one.
- About you: a full stop after your name (`Thanks,` then `Kunal.`) is no longer saved as part of the name, and a saved `Kunal.` now reads as `Kunal`.
- About you: pasting a list no longer cuts a year off the start of a fact (`2024. Moved to Berlin` stays whole). Only list numbers up to three digits are removed.
- About you: a fact made only of short words, such as `I live in Pune`, is now used when what you write mentions all of it. Facts that share just one or two words with what you write are still left out.
- About you: text you finish with Tab no longer counts as typed when Pith watches for a sign-off you repeat.
- Match the person I write to: greetings to a group or a role (`Hey Bro,`, `Hi Man,`, `Dear Hiring Manager,`, `Hello World`) are no longer taken for a person. A person found only from a greeting now needs five sentences before their examples replace the usual ones. A person from a chat title, or from the To box of an email, still needs three.
- Match the person I write to: in an email, a single name in the To box counts as the person, with or without a matching greeting. This works when Pith can read the To box (Nearby text is on) and the box is labelled To.
- `typing_bench` no longer asks again at the end of the right words when the engine would keep showing the rest of a suggestion; it asks after the first character that differs.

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

[Unreleased]: https://github.com/kunalgoesbyken/pith/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/kunalgoesbyken/pith/compare/v0.4.4...v0.5.0
[0.4.4]: https://github.com/kunalgoesbyken/pith/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/kunalgoesbyken/pith/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/kunalgoesbyken/pith/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/kunalgoesbyken/pith/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/kunalgoesbyken/pith/compare/v0.3.5...v0.4.0
[0.3.5]: https://github.com/kunalgoesbyken/pith/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/kunalgoesbyken/pith/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/kunalgoesbyken/pith/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/kunalgoesbyken/pith/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/kunalgoesbyken/pith/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/kunalgoesbyken/pith/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/kunalgoesbyken/pith/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kunalgoesbyken/pith/releases/tag/v0.1.0
