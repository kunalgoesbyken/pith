# Using Pith

The tray shows what Pith is doing (Ready, Paused until 14:35, Skipped: password field, Loading model). It pauses Pith for 15 minutes, an hour or until you resume, turns it off in the app you were just using, and turns it off there for 15 minutes only (Turn off in this app for 15 min; the same item then reads Off in this app until 14:35 and resumes when you click it). Check for updates in the same menu asks GitHub for the latest release and shows the result there; the release page opens in your browser only when you click it. With Check for updates daily on in Settings, General (on by default), Pith also asks when it starts and then once a day, and shows a notice the first time it sees a newer version. If you installed Pith with `pith-setup.exe`, it also downloads the update in the background and the same menu item then reads Update ready — restart Pith. Click it to update now, or do nothing: the update is applied the next time you start Pith. Pith never restarts by itself, so it never interrupts your typing. Copies from `pith.exe`, the zip, Scoop or winget are not updated by Pith; use `scoop update pith`, `winget upgrade` or download the new file. In a code editor, which Pith skips by default, the same item reads Allow Pith in that app.

Two keys are yours to set, in Settings, Shortcuts or in `config.toml`. Turn Pith on or off works in every app and shows a notice with the new state. Send a real Tab, while a suggestion is showing, types a normal Tab into the app instead of keeping the suggestion; it uses Ctrl and Shift only. Both are empty until you pick a key, so nothing is taken from other apps by default.

Settings changes apply at once:

- Enabled, fix typos, and how often suggestions appear (Fewer, Normal, More)
- Suggestion length (Short, Normal, Long)
- The model (Small, Standard or Large, with the recommended one marked). Choosing one downloads it if needed and switches without a restart; downloaded models are kept
- Ghost text opacity
- Your stats: suggestions seen and accepted today and in total, and the time they saved you
- The apps with their own setting: where Pith is turned off, and the code editors where you turned it on
- Start with Windows (off by default)
- Open data folder, Copy diagnostics (version, system, model, settings and the last 50 log lines, with no text you typed, for bug reports; on Linux `pith --diagnostics` prints the same), Delete model and data

Settings also warns when something else suggests in the same fields: Windows text suggestions for hardware keyboards (with a button to turn them off), PhraseExpress or Lightkey.

When an app reports no caret, or a caret Pith cannot trust, the suggestion shows in a small pill just below the field, or inside its bottom edge when there is no room. The pill keeps its own background and contrast, so the opacity setting does not apply to it.

The pill is also used when the only text after the caret on the line is closing punctuation, such as `)`, `]`, `"`, `.`, `?`, `」` or `）。` (closing brackets and quotes, and terminal punctuation in any script, by Unicode property). Pith suggests the words that belong before it and shows them in a pill that starts at the caret, just below its line, so the suggestion never sits on top of the punctuation. In a field with several lines the pill covers the start of the line under the caret while it is shown. The pill spans from the caret to the right edge of the field (or of the screen when the app does not report a field) and wraps up to four lines. When the suggestion does not fit, Pith cuts it to the longest run of whole words that does and still fits the rules above, and accepting inserts only those; when not even one word fits on the first row, nothing is shown, the tray says "Skipped: no room for the suggestion", and Pith tries once more when the window or the caret moves and again whenever you edit the text. Resizing a field without moving the caret does not count as a move unless the pill is anchored to the field itself, so Pith usually waits until you type. This applies to every pill and to the ghost text, so what you accept is always what you saw. A suggestion that repeats the punctuation after the caret is dropped (`could you send it` before `?`, not `could you send it?`), and so is one that ends in a comma, semicolon or colon (or the equivalent in another script), ends a sentence in front of punctuation that already ends one (`soon.` before `).`), closes a bracket it did not open or runs over more than one sentence (an abbreviation such as `Dr. Smith` counts as a sentence break, so suggestions containing one are dropped). Accepting inserts at the caret and leaves the punctuation where it is. Any other text after the caret on the line (a word, an opening bracket, a symbol) still skips the suggestion.

Pith pauses and frees the model while Windows battery saver is on.

## First run

The first start opens a welcome window. It shows the model downloading (how many MB are done and about how long is left), then checked and loading, then `Model ready` with a green tick. If the download fails, the window says why and its button reads Retry. Once the model is ready, a practice box opens with the start of a sentence. Click at the end of it and pause for a second: the rest appears in grey. Press Tab to keep the next phrase, Shift+Tab to keep one word and Esc to hide it. Each key in the window gets a tick the first time it works in the practice box. The keys shown are the ones in your settings.

Tab can clash with other tools that suggest text: Word and Outlook text predictions, Gmail Smart Compose and Windows text suggestions. Pith already stays quiet when any text follows the cursor, which covers a longer grey suggestion. On Windows, in Chrome and Edge, it also stays quiet when Gmail Smart Compose or Outlook on the web shows only a grey closing mark such as `.` or `?` after the cursor (the tray says `Skipped: another tool is suggesting`), and it comes back when that mark is gone. It does this by comparing the colour of the closing mark with the text before the cursor. Windows text suggestions are a list you pick from with the arrow keys and Enter, not grey text, and Pith shows a Review row on Home when they are on. Word, classic Outlook and Linux are not detected. The welcome window says how to turn those off, and [troubleshooting.md](troubleshooting.md) lists the steps, along with an ordered checklist for when no suggestion shows.

## Keeping a suggestion

Tab keeps a phrase: the suggestion up to the next comma, semicolon, colon, full stop, question mark or exclamation mark, or the end of the suggestion when it has none. What is left stays in grey, so another Tab keeps the next phrase. Shift+Tab and Ctrl+Right keep one word, and Esc hides the suggestion. `tab_accepts = "all"`, or Tab keeps in Settings, General, makes Tab keep everything instead.

- A phrase is cut with Unicode rules, not a word list: the marks are the characters Unicode calls terminal punctuation, in any script (`,` `;` `:` `.` `?` `!` `…`, `、` `。` `，` `।` and more). A phrase always holds at least one whole word and never ends inside one.
- A mark only ends a phrase when a space or the end follows it, so `3.5`, `1,250`, `9:30` and `https://example.com` stay whole, and so do `e.g.`, `a.m.` and `U.S.`. Chinese, Japanese and the other scripts written without spaces end a phrase at the mark with no space after it. Closing quotes and brackets stay with the phrase they close.
- `Dr.` and other short forms with one letter after the dot are not told apart from the end of a sentence, so a phrase can end there.
- The suggestion that is left is not asked for again, so a second Tab costs no model time.

## Writing a reply

Put the cursor in an empty reply box, or one with under 12 characters in it, and press the force-trigger key (Ctrl+Shift+Space). When the text around the box holds a message to answer (see Nearby text), Pith writes a reply of up to three sentences instead of one short suggestion, and Tab keeps all of it. If it does not fit in the space Pith has to draw it, Pith shows the part that does and the rest follows on the next Tab. The reply stops after three sentences, at the end of the model's text, or at the token budget, in which case it is cut back to the last full stop. Line breaks in it are turned into spaces, so it is one line of text; it stops at a third line break.

- The text sent to the model is the subject and recipient lines, then the message, then the line `My reply to this message:`. That line is always English, and the box's own label and caption are left out. Replies read best for an email in English. A small model can repeat itself or answer a very short chat message badly, and in some other languages it answers in English or copies the header lines, so read a reply before you send it.
- It is only asked for with the force-trigger key. Typing, the pause before a suggestion and the other keys work as before, so the speed of normal suggestions does not change. A reply takes longer because it is longer (`reply_max_tokens`, 80 by default).
- With no message to answer, or with Use nearby text turned off or a remote server set, the key works as it always did, and an empty box is still skipped.
- There is no Tab-twice shortcut: Tab is only taken from an app while a suggestion is showing, and taking it in every empty box would break Tab everywhere.

## Typo fixes

When you type a space after a word the Windows spell checker does not know, Pith shows the correction in a pill under the caret instead of a completion, for example `teh → the`, with the fix in stronger text. Tab (or Shift+Tab or Ctrl+Right, or any key you set in `accept_keys` or `accept_word_keys`) replaces the word and keeps the space and the caret where they were. Esc dismisses it, and so does typing on without taking it: either way that word is not offered again until you restart Pith. The completion for that spot waits while the check runs (the first check of a session can take a moment while Windows loads its dictionaries; Pith waits at most one second) and while the fix is shown, then carries on once you accept, dismiss or type. In manual trigger mode no fix is offered unprompted.

- It works in every language Windows has a spell checker for. Pith asks for the language of your current keyboard layout (`en-US`, `de-DE`, `hi-IN`) and falls back to the language without its region. With no checker for that language, nothing is offered. The language is the layout's, not the text's: words of another language typed on the wrong layout are checked against the layout's dictionary, and the one-edit rule is the only guard against a wrong fix. Words you added to the Windows dictionary count as correct, and your Windows autocorrect list is honoured.
- Only the word just before the caret and the space you typed are checked, and only when the checker finds exactly that word wrong and the best suggestion is one edit away (a swapped, missing, extra or wrong letter) or comes from your autocorrect list. A fix is always a single word of at most 32 letters, so autocorrect entries that expand into several words are ignored. Anything less certain is left alone.
- It never touches a password field, text after the caret, a word under three letters, a word with digits, an ALL-CAPS word or one with capitals inside it (`NASA`, `iPhone`), a capitalised word in the middle of a sentence (names), or a word that is part of a URL, an email address, a path, a hyphenated word or an identifier. Blocked apps, pauses and the per-app switch in the tray apply here as they do to completions.
- Applying a fix selects the word through UI Automation, checks that the selected text is exactly the word you typed, and pastes the correction over it, so it is one undo step. If the app cannot select the word, or the selection does not read back as that word, nothing is replaced and that word is not offered again until you restart Pith. If focus moves to another field or the field cannot be read before the selection happens, nothing is replaced and the word can be offered again. If the field changes while the selection is being made, nothing is pasted, the word is not declined, and the caret is put back if you have not changed the selection yourself. Until the word is selected (at most three seconds), Pith starts no completion or spell check; the paste itself then lands as a normal edit.
- When you type the space while a completion is already showing and the word matches its start, Pith keeps typing through that completion and does not check the word.
- The Fix typos toggle in Settings, or `typo_fix = false`, turns it off.

## Nearby text

Pith adds a few lines from around the box you type in to the start of the prompt, so a reply knows what it replies to: the box's own label, the subject and recipient fields above it, the headings and captions near it and the last message of the conversation above it. Lines are the app's own words in any language, with no labels added by Pith.

- Windows walks the UI Automation tree upwards from the field (at most 6 levels, 12 siblings each, about 60 ms) and Linux walks the AT-SPI tree the same way. The result is cached per field and window title, so typing costs nothing extra, and a new walk happens when the field or the title changes or when the box is cleared after a send.
- The window title goes to the model too, cut at the first " - ", " – ", " — " or " | " so the app name and anything after it stay out, and left out when it repeats what you typed (Notepad names each tab after the first line of the document).
- Password boxes, hidden and off-screen items and lines that are mostly symbols or numbers are skipped, and so is anything the title or your own last 200 characters already say.
- The lines go before the text you typed, so the model's cache is reused while you type. They are capped at `nearby_tokens` (300) and by what is left of `context_tokens` after the text you typed. The first suggestion in a field takes a little longer because the lines are read by the model once.
- With `remote_url` set nothing from around the box is sent, only the text you typed as before. The Use nearby text switch in Settings, Privacy, or `nearby_context = false`, turns the whole feature off.

## Recent work

When you turn on Use what I worked on recently in Settings, Privacy (Windows only for now), Pith remembers text from the windows you looked at in the last 45 minutes, so one sentence can use a date from your calendar and a price from an email. Nothing is remembered until you turn it on.

- About 3 seconds after a window comes to the front and you are not typing, Pith reads the text on screen in it (a web page, a document or a message list) and keeps short snippets. It reads the window again after a minute, and again when its title changes (a new tab or a new email).
- While you write, Pith scores the snippets against the sentence you are on and the text around the box. It keeps one or two only when they clearly match, and puts them in front of your text in the model's prompt. If nothing matches, the prompt is the same as without it.
- When a suggestion uses a detail from one of them (a word or number you had not typed), a small label under the suggestion says where it came from, for example `from chrome: Calendar`. A suggestion that does not use one has no label.
- The text stays in memory. It is never saved, never in the log or the diagnostics, and never sent anywhere. It is forgotten after 45 minutes, and when you turn the switch off, pause Pith, lock Windows, turn Pith off in an app or quit. At most 16 windows and 64 KiB are kept.
- It never reads password boxes, windows that contain one, password managers, terminals, code editors you have not allowed, apps you turned Pith off in, or windows whose title says private, incognito, sign in or log in. Private windows are recognised by their title in English, so if you use a browser in another language, turn the switch off while you use private windows.
- Matching is by words, not meaning. A snippet needs at least two shared words of four letters or more (or numbers, or two-character pairs in Chinese and Japanese), one of them rare in what Pith has seen and six letters or longer (or a number), so a snippet about "lunch" will not help a sentence about "dinner", and common words like "that" and "with" never count. With `remote_url` set it is off.
- Linux does not read other windows yet.

## About you

When you turn on Use what Pith knows about me in Settings, About you (Windows only for now), Pith can use a short list of facts that you own: your name, your role and company, the people you write to, or a line like `I live in Bengaluru`. Nothing is used until you turn it on.

- Type the facts in Settings, one per line, up to 40 lines of 160 characters. Empty and repeated lines are dropped.
- Or ask ChatGPT or Claude to list every memory they have stored about you, paste the answer into Bring in what ChatGPT or Claude know, press Review and skip any line you do not want. Pith removes code fences, bullets, numbers and `[date] -` from each line. Nothing is saved before you press Add.
- A fact goes into the prompt only when it matches what you are writing, with the same word matching as Recent work (at least two shared words, one of them rare, so `My manager is Priya` helps when you write both manager and Priya), and the suggestion shows `from About you` when it used one. If nothing matches, the prompt is the same as without it.
- Sign-off: save a line like `Sign-off: Thanks, Kunal`. When you type a closing line such as `Thanks,` after some text, the name comes next. A closing needs the comma, is on its own line and follows text.
- Pith noticed: with the switch on, if you end three messages with the same closing and name, Settings shows `You sign off with "Best, Kunal"` with Keep and Not now, and a tray notice tells you. Pith only looks at what you type, never at what you read, and saves nothing unless you press Keep.
- The facts are encrypted with your Windows account in `about.bin`, never sent, never in the log. Forget all removes them. With `remote_url` pointing to another computer they are not used (a server on this PC still counts as this PC). Linux has no About you screen yet.

## Memory

When you turn on Remember what I write and work on in Settings, Memory (Windows only for now), Pith keeps sentences you wrote and short notes from windows you used, each with its app, window title and time, for 30 days. A suggestion can then use something you wrote or saw last week, and a label under it says where it came from, like `from Outlook: Re: Q3 offsite`. Nothing is saved until you turn it on.

- What it keeps: a sentence only when you typed it yourself (not pasted, not accepted from a suggestion), and a few lines from a window after you stopped typing in it for about 3 seconds. Sentences or lines with a link, an email address, a number of more than two digits, a long code-like word, or the words password, secret, verification code or private key are dropped. A suggestion you accepted never counts as something you wrote. A note you delete does not come back from the same window for 30 days. Nothing is kept from password boxes, sign-in pages, private windows, password managers, apps turned off in Pith, or while Pith is paused.
- When it is used: an item goes into the prompt only when it shares at least four words with what you are writing (Recent work needs two), one of them rare, and the suggestion shows where it came from. Newer items and items from the same app rank a little higher. If nothing matches, the prompt is the same as without Memory.
- Apps: Memory remembers only from the apps listed on the page. An app appears there once Pith remembers something from it. Remove it to forget what was saved from that app and stop saving more; Allow brings it back.
- Memory page: search what is saved, Delete one item, Forget everything. Pause memory in the tray menu stops saving and using it until you resume or quit.
- Limits: 30 days, at most 2,000 items and 512 KB of text. When it is full the oldest items go first.
- Search by meaning (off by default): also finds notes that mean the same with different words. It downloads a 31 MB model once (`minishlab/blink-8M`, MIT) from Hugging Face when you turn it on, checks its SHA-256 and resumes if the download stops. English text only; other scripts use word matching.
- Encrypted with your Windows account in `memory.bin`. Other programs running as you could still read it. Never sent, never in the log. With `remote_url` pointing to another computer it is not used or saved. Linux has no Memory screen yet.

## Your style

When you turn on Learn my writing style in Settings, Privacy & data, Pith remembers the finished sentences in which you kept a suggestion with Tab, so later suggestions sound more like you. Nothing is learned until you do.

- A sentence is learned only after you accept part of a suggestion and then finish that sentence with a full stop, a question or exclamation mark, or a new line. Only the sentence you finished is kept, between 12 and 160 characters of ordinary prose. Sentences with an email address, a link, a long number or a code-like word are dropped.
- Up to three of the most recent sentences from the same app and the same script (Latin, Devanagari, Han, Arabic and so on) go in front of the text you typed, within 96 tokens. This works in any language and needs no model change. A small model can repeat an example word for word.
- Sentences carry over between conversations in the same app. They are never used in another app. Turning Pith off in an app forgets what it learned there, and nothing is learned while Pith is paused.
- With `remote_url` set nothing is sent: the examples are left out, so the server sees only the text you typed as before.
- Settings lists every remembered sentence with the app it came from. Forget removes one, Forget all removes the file. Turning the switch off stops learning and stops using the sentences, and they stay in the list until you remove them.
- Match the person I write to (experimental, off by default, needs Learn my writing style) keeps your sentences per person. Pith finds the person from a Slack or Discord direct message or a Teams chat title, or from a greeting you typed such as "Hi Priya," or "Hello Priya Sharma," (a capitalised name and a comma). With three or more sentences for that person in the same app, they replace the usual examples. If the title and the greeting name different people, or there is no clear name, Pith uses the usual examples. Gmail and Outlook titles show your own account, not the person you write to, so there only a greeting counts. Settings lists each person; Forget removes the person and their sentences.
- On Windows the file is encrypted with DPAPI, so another Windows account or a copied disk cannot read it, but a program running as you can. On Linux there is no encryption: `~/.local/share/pith/style.toml` is a plain file that only your account can read (mode 0600 in a 0700 folder), and you remove sentences by editing or deleting it while Pith is closed.
