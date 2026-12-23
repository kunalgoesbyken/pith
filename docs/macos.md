# macOS (Apple silicon, experimental)

CI builds, starts and installs the app on a macOS runner. No release carries it yet, and nobody has run it with a real keyboard, so treat everything here as untested on a real Mac.

## Install

`packaging/macos/install.sh` (attached to a release as `install-macos.sh` once macOS releases are on) installs `Pith.app` to `~/Applications`, checks the download against `SHA256SUMS`, clears the quarantine flag and opens it. Run it again to update. If you unzip the archive yourself, macOS blocks the first start: open System Settings, Privacy & Security and click **Open Anyway**. Then move `Pith.app` to Applications before you turn on Start at login: an app opened straight from Downloads runs from a temporary copy that macOS removes, so Pith refuses to write the login item from there and says so.

## Permissions

- **Accessibility** lets Pith read the focused field and see the accept keys. Pith asks for it on the first start.
- **Input Monitoring** is asked for only if macOS refuses the key tap while Accessibility is already allowed. Pith then says so in a dialog with a button that opens the right page, and writes the reason to `pith.log` once.
- If you turn Accessibility off while Pith runs, or it is off at the next start, Pith shows a dialog and writes a line to `pith.log`. A missing permission is never silent.

## Updates and the Accessibility entry

Apple says macOS tracks an app by its designated requirement, and that ad hoc signed code has no stable one, so version N+1 is a different app from version N (Apple Developer Forums, thread 795739). Pith has no paid Apple developer account, so the build is signed in one of two ways:

- **Ad hoc** (the default). The designated requirement is the hash of the exact build, so every update looks new to macOS. The old Pith entry can stay ticked in the Accessibility list and stop working. `install-macos.sh` compares the designated requirement of the old and the new app and, when they differ, runs `tccutil reset Accessibility` and `tccutil reset ListenEvent` for Pith, so macOS asks again. If you update some other way, Pith notices that it was allowed for an older version and tells you to select Pith in the Accessibility list, click the minus button and open Pith again.
- **A self-made certificate** (`packaging/macos/make-cert.sh`, stored as the repository secrets `MACOS_SIGNING_P12` and `MACOS_SIGNING_PASSWORD`). The designated requirement then names the certificate, so it is the same on every release and `install-macos.sh` leaves the entry alone. CI checks that the requirement is identical for two different builds signed with one certificate, and different for two ad hoc builds. CI cannot check what macOS does with a grant, because a runner cannot grant Accessibility.

Pith is not notarized: that needs a paid Apple developer account.

## Settings macOS does not use

There is no settings window and no hot reload yet: Open settings opens `config.toml`, and edits apply the next time Pith starts. These settings do nothing on macOS yet, and Pith says so in `pith.log` and in one notice at start when you have turned any of them on: `dictation`, `ask`, `recent_work`, `about_you`, `long_memory`, `memory_meaning`, `fact_check`, `source_calendar`, `source_outlook`, `source_thunderbird`, `waiting`. `typo_fix`, `expand_notes` and `hide_from_capture` default to on and also do nothing here, so the suggestion is visible in screen sharing.

## Input methods

Pith treats a field as composing, so it shows nothing and leaves Tab to the input method, while the field reports marked text (`AXTextInputMarkedRange`), which AppKit text views and Safari do. Chromium, Electron and Java apps do not answer that question. In them Pith falls back to the selected input source: while it is an input method mode (Pinyin, Kana, Hangul and similar) or an input method that has no modes, other than the Roman sub-mode of a Japanese input method, Pith stays quiet for the whole time, even between words. A plain keyboard layout, including Devanagari layouts, never counts as composing.

## Accept key wait

A held accept key waits for a fresh read of the field: three times the last read time, at least 400 ms and at most 1,000 ms. If the read has not come by then the key goes to the app and the suggestion is not inserted.

## Keys

Tab, Right, Esc, Space and the function keys sit at the same place on every keyboard. A letter in a key such as `Ctrl+J` is looked up in the current keyboard layout (the ASCII capable one, like the system shortcuts), so it is the key labelled J on Dvorak or AZERTY. If the lookup fails, the US positions are used. Digits keep their US positions. The paste that inserts a suggestion into a field that refuses the direct insert uses the same lookup for the V key.
