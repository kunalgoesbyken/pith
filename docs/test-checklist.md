# Test checklist

Run this on a release build before promoting Pith or shipping a big change. Tick each box, and write the app, the Pith version and what you saw next to anything that fails. For a failure, press Copy diagnostics in Settings, Privacy & data and keep the result.

Use a PC that has never run Pith, or delete `%APPDATA%\Pith` and `%LOCALAPPDATA%\Pith` first, so you see what a new user sees.

Never press Enter in a chat app while testing. Test in a chat with yourself (Teams) or a server only you are in (Discord).

## 1. Install and first run

- [ ] `pith-setup.exe` from the latest release runs. If Windows says the publisher is unknown, More info, then Run anyway works. On Windows 11 with Smart App Control on, there is no Run anyway: the release notes, the README and the site must say so.
- [ ] The welcome window shows the model downloading, with MB done and time left, then `Model ready` with a green tick.
- [ ] Unplug the network during the download: the window says why it failed and the button reads Retry. Plug it back in, press Retry, and the download carries on from where it stopped.
- [ ] The practice box: grey text appears after a pause, and Tab, Shift+Tab and Esc each get a tick.
- [ ] The tray icon is there and its top line reads `Ready`.
- [ ] Pith shows up in Settings, Apps, Installed apps.
- [ ] `pith.exe` on its own (no install) starts and works.
- [ ] The portable zip with a `data` folder keeps its settings and model in that folder.
- [ ] `scoop install pith` installs the current version.
- [ ] Update: install the previous release with `pith-setup.exe`, start it, wait for the tray to read Update ready, restart Pith, and check that Settings shows the new version and your settings are still there.

## 2. Suggestions

In Windows Notepad first, then in every app in section 5:

- [ ] Type the start of a sentence and pause: grey text appears right after the cursor, in the same size and line as your text.
- [ ] Tab keeps the next phrase, up to a comma or full stop. The rest stays grey, and another Tab keeps it.
- [ ] Shift+Tab and Ctrl+Right keep one word.
- [ ] Esc hides the suggestion and types nothing.
- [ ] Typing the same letters as the grey text keeps the suggestion going. Typing something else replaces it.
- [ ] Ctrl+Shift+Space asks for a suggestion right away.
- [ ] Click into the middle of a line, or arrow into it: nothing shows and the tray reads `Skipped: text after the cursor, not typing here`. Type a letter at a gap between words: a suggestion shows in the pill, Tab inserts it and the text after the cursor stays, with one space at each join.
- [ ] Put the cursor inside a word and type: nothing shows and the tray reads `Skipped: cursor is inside a word`, also after Ctrl+Shift+Space.
- [ ] Before closing punctuation, such as the cursor before `?`, the suggestion shows in a pill below the line, and Tab inserts it before the `?`.
- [ ] Selecting text hides the suggestion.
- [ ] Tab works normally when no suggestion is showing.
- [ ] Moving or resizing the window does not leave grey text in the wrong place.

## 3. Typo fixes and replies

- [ ] Type `teh ` (with the space): a pill shows `teh → the`, Tab fixes it, and one Ctrl+Z undoes the fix.
- [ ] Names in the middle of a sentence, `NASA`, `iPhone`, words with digits and URLs are never "fixed".
- [ ] In Notepad type `mtg tmrw 3pm ok?` and press Ctrl+Shift+Space: a pill shows the line written out, Tab replaces the line, and one Ctrl+Z brings the shorthand back. `mtg tmrw ok?` never gains a time.
- [ ] In Gmail, open a reply to an email, leave the box empty and press Ctrl+Shift+Space: Pith writes a short reply and Tab keeps all of it.

## 4. Where Pith must stay quiet

- [ ] A password field on a sign-in page: nothing shows, and the tray reads `Skipped: password field`.
- [ ] A password manager and the Windows sign-in screen: nothing shows.
- [ ] Windows Terminal: nothing shows.
- [ ] VS Code: off until you choose Allow Pith in that app in the tray.
- [ ] An app run as administrator: nothing shows, nothing breaks, and the tray status says `Skipped: app runs as administrator` until you switch away.
- [ ] Google Docs: nothing shows. It is listed as not supported yet.
- [ ] After any of the above, open Settings, Home: the row Why is nothing showing in <app>? still gives that reason in plain words. Report this opens the bug form with version, system, app and reason filled in, and nothing you typed, no window title and no folder name.

## 5. Apps

Before Word and Outlook, turn off their own text predictions (File, Options, see [troubleshooting.md](troubleshooting.md#tab-already-does-something-else)), because Pith cannot see them and both use Tab.

For each app, check: grey text shows in the right place, Tab, Shift+Tab and Esc work, and it stays quiet when you click into text. Write pass, fail (with what happened) or not tested.

| App | Shows in the right place | Tab / Shift+Tab / Esc | Quiet when you click into text | Notes |
|---|---|---|---|---|
| Windows Notepad | | | | |
| Chrome: a plain text box | | | | |
| Gmail in Chrome | | | | |
| Edge: a plain text box | | | | |
| Outlook on the web | | | | |
| Word | | | | |
| Outlook (classic) | | | | |
| Outlook (new) | | | | |
| Teams | | | | |
| Discord | | | | |
| Slack | | | | |

Only apps that pass every column go on the website and in the README's Works row. List an app that fails under Not yet with its bug, and leave untested apps out.

## 6. Tray and shortcuts

- [ ] Pause for 15 minutes: the tray reads `Paused until <time>`, nothing shows, and Resume brings it back.
- [ ] Turn off in this app: nothing shows in that app, other apps still work, and Turn on in that app brings it back.
- [ ] Turn off in this app for 15 min: the tray shows the end time, and it switches back on by itself.
- [ ] Ignore 12 suggestions in a row in one app: Pith pauses in that app, and the tray offers Resume.
- [ ] With Memory on, Pause memory for 30 min: the tray reads `Memory paused until <time>`, suggestions keep showing, nothing new is saved and no memory is used. It ends by itself at that time, and Resume ends it early.
- [ ] Set a Turn Pith on or off key in Settings, Shortcuts: it works in every app and shows a notice.
- [ ] Check for updates says you are up to date.
- [ ] Quit closes Pith and removes the tray icon.

## 7. Settings

- [ ] Every page opens: Home, General, Shortcuts, Apps, Model, About you, Memory, Privacy & data.
- [ ] Home, Waiting for you: off by default. Turn it on with Memory on and type "I'll send it by Friday" in a text box: after Memory saves it, the sentence shows with Done and Not this, the tray shows one line with the count, and nothing pops up. Done removes the item for good, and forgetting the sentence in Memory removes it too.
- [ ] Each change in General applies at once without a restart.
- [ ] Model: the rows show Speed and Accuracy bars, the recommended model is marked, Download and use downloads and switches, and Delete removes a model you are not using.
- [ ] Light and dark Windows theme both look right.
- [ ] Display scale 100%, 150% and 200%: no cut-off text or overlapping controls.
- [ ] Start with Windows: turn it on, sign out and in, and Pith starts. Turn it off again.
- [ ] Welcome window, last step, installed copy: Start Pith when I sign in is on and one click turns it off; the portable exe never shows it. An installed copy from before this choice shows one notice, once.
- [ ] Auto-pause: ignore 12 suggestions in a row in one app. One notice names the app, the status reads paused here while it is in front, Home has a Resume row, it ends by itself after an hour, and turning off Pause after I ignore suggestions releases it. Backspacing or clicking away does not count.
- [ ] Pause until I resume, then quit and start Pith: it is still paused, a notice says so, Home says it survives a restart.
- [ ] Kill Pith in Task Manager, start it again: one notice says it did not close cleanly and points to Copy diagnostics.
- [ ] Start a different version while one runs: a question names both versions and offers to switch; Yes quits the old one and starts the new one.
- [ ] Focus a text box Pith cannot read: the status says it cannot read this text box; focus a button: it stays Ready. Copy diagnostics lists every app Pith has seen.
- [ ] Uninstall the installed copy: the Pith data folder is gone, `config.toml` stays, a chosen Models folder stays. An update keeps the data.
- [ ] Open data folder opens the right folder.
- [ ] Copy diagnostics copies text with no words you typed in it.

## 8. Speed and resources

- [ ] Typing feels normal with Pith on: no lag or dropped keys in Notepad, Chrome and Word.
- [ ] On the lowest-spec PC you have, the recommended model shows suggestions without a long wait.
- [ ] Task Manager, while idle: CPU near 0%, and memory close to the model's size shown in Settings.
- [ ] Battery saver on a laptop: the tray reads `Paused while battery saver is on`, and Pith resumes when it is turned off.

## 9. Uninstall

- [ ] Settings, Privacy & data, Delete model and data removes the models and data.
- [ ] Settings, Apps, Installed apps, Pith, Uninstall removes the program and the Start menu shortcut.
- [ ] After deleting `%APPDATA%\Pith` and `%LOCALAPPDATA%\Pith`, nothing of Pith is left ([uninstall.md](uninstall.md)).
- [ ] `scoop uninstall pith` removes the Scoop copy.

## 10. Before promoting

- [ ] The website's app list matches the passing rows in section 5.
- [ ] The README's Where it works table matches section 5.
- [ ] Every download link on the website and in the README gets the latest release.
- [ ] The screenshots and demo clips show the current version.
- [ ] The old site address redirects to the new one.
