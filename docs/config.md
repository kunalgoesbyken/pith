# Config

Every setting lives in `%APPDATA%\Pith\config\config.toml`, or in `config.toml` inside the `data` folder when Pith is portable (see the end of this page). An invalid value is reported in the tray, and the defaults are used until you fix it.

| Key | Default | Meaning |
|---|---|---|
| `enabled` | true | suggest at all |
| `model` | recommended for your PC | one of `granite4-350m`, `standard`, `large` or `qwen3.5-2b` (the list is in [README.md](../README.md#models)); the removed `small` and `lfm2.5-350m` load as `granite4-350m`, `lfm2.5-1.2b` as `standard` and `qwen3.5-0.8b` as `large`; absent until you choose one in Settings. A name that is not on the list makes Pith ignore the settings file and say so, like any other bad value |
| `model_path` | none | any GGUF file; overrides `model`. Settings, Model, Choose file sets it, and Use the built-in models removes it |
| `models_dir` | none | the folder the built-in models are downloaded to and read from. An absolute path is used as it is; a relative path is relative to the folder that holds `config.toml`; an empty value means none, which is the `models` folder inside Pith's data folder. Settings, Model, Models folder, Change sets it. Changing it does not move the models already downloaded, and a folder that does not exist yet is created by the next download. Delete model and data does not remove a folder you chose. Ignored while `model_path` or `remote_url` is set |
| `threads` | 0 | 0 = half the logical cores, at most 4 |
| `context_tokens` | 1024 | model context; at most 16384 and at least `max_tokens` + 64 |
| `context_chars` | 1200 | characters before the caret used as the prompt |
| `min_context_chars` | 12 | characters of text before the caret needed before suggesting automatically |
| `debounce_ms` | 120 | pause before asking the model |
| `max_words` | 6 | longest suggestion; set by Suggestion length |
| `max_tokens` | 16 | token budget for one suggestion; set by Suggestion length |
| `reply_max_tokens` | 80 | token budget for a reply written with the force-trigger key, at most three sentences; at least 1. It is cut to `context_tokens` minus 64 when the model context is small |
| `min_first_word_logprob` | -1.0 | confidence the model needs in the next word before it suggests one: after a space, or right after a word you finished. Raise it toward 0 for fewer, safer suggestions; set by Suggestions. A remote server that returns no logprobs has unknown confidence, so this gate lets its suggestions through |
| `min_word_end_logprob` | -1.2 | confidence the model needs in the rest of a word you are typing, judged only among words that start with the letters you typed; set by Suggestions. Scripts written without spaces (Chinese, Japanese, Thai, Lao, Khmer, Myanmar) always use `min_first_word_logprob`. A remote server's confidence is its first token's logprob |
| `min_continue_logprob` | -0.8 | a suggestion stops at the first later token below this, so it ends before the model starts guessing |
| `hide_from_capture` | true | keep Pith's suggestion, pill and source label out of screen sharing (Zoom, Meet, Teams), screenshots, the Snipping Tool and screen recordings. You still see them. Applies at once when you change it in Settings, Privacy. Windows 10 version 2004 (build 19041) or newer; an older build can only show an empty box in a capture, and a Windows without desktop composition may not hide anything, in which case Pith writes one line to `pith.log`. Ignored on Linux. Settings and the welcome window are not hidden |
| `ghost_opacity` | 50 | ghost text strength, 10 to 100 percent; raised automatically to keep 3:1 contrast |
| `trigger_mode` | auto | `auto` suggests as you pause; `manual` only on the force-trigger key |
| `tab_accepts` | phrase | what `accept_keys` take: `phrase` keeps the suggestion up to the next comma, semicolon, colon, full stop or similar mark (the whole suggestion when it has none) and leaves the rest showing for the next press; `all` keeps everything. A reply written with the force-trigger key is always kept whole. Set by Tab keeps in Settings |
| `accept_keys` | ["Tab"] | keys that accept a phrase or the whole suggestion, as `tab_accepts` says, e.g. `["Tab", "Right"]` (Right accepts only at the end of the text) |
| `accept_word_keys` | ["Shift+Tab", "Ctrl+Right"] | keys that accept one word |
| `accept_race_ms` | 150 | a key pressed this soon after a suggestion appears goes to the app, so a Tab you were already typing is not swallowed |
| `force_trigger` | true | register the force-trigger key |
| `force_trigger_key` | Ctrl+Shift+Space | asks for a suggestion now, even where short or non-prose text is skipped. In an empty box, or one with under `min_context_chars` of text, that has a message nearby, it writes a whole reply instead (see `reply_max_tokens`) |
| `toggle_key` | none | a key that turns Pith on or off from any app, e.g. `"Ctrl+Shift+F9"`. It needs Ctrl or Alt, or a function key, because it works everywhere and a plain key would stop you typing. Turning on also ends a pause you started. Pith shows a notice with the new state |
| `tab_through_key` | none | a key that types a real Tab into the app while a suggestion is showing, e.g. `"Ctrl+Shift+Tab"` (Ctrl and Shift only; Alt and Win would open a menu). The held Ctrl or Shift is lifted for that one Tab. Without a suggestion the key does nothing special |
| `idle_unload_secs` | 300 | free the model after this much idle time (0 = never) |
| `pause_on_battery_saver` | true | pause and free the model while battery saver is on; PCs without a battery are unaffected |
| `auto_pause_after` | 12 | stop suggesting in an app after this many ignored suggestions in a row (0 = never); the tray offers Resume. Before that, each of the first three ignored suggestions in a row raises both confidence floors by 0.1 in that app, and taking a suggestion lowers them again |
| `smart_space` | false | add a space after accepting the last word of a suggestion |
| `typo_fix` | true | offer the correction of a misspelled word you just finished, using the Windows spell checker |
| `blocked_apps` | [] | extra process names to ignore. Terminals, password managers and sign-in screens are always ignored, and so are code editors unless listed in `allowed_apps` |
| `allowed_apps` | [] | code editors to turn Pith on in: `Code`, `Cursor`, `devenv`, `idea64`, `pycharm64`, `rider64`, `zed`. Any other name, including a terminal or password manager, is ignored. Pith completes prose, not code: it skips only lines that are mostly symbols or numbers, so expect suggestions in comments and some in code |
| `nearby_context` | true | read the label, subject and last message around the box to help the suggestion; never password boxes, never sent to a remote server |
| `nearby_tokens` | 300 | most tokens of that text added to the prompt, at most half of `context_tokens` |
| `style_memory` | false | learn the finished sentences in which you accept a suggestion and use the latest three from the same app as examples; stored encrypted on Windows, never sent |
| `people_memory` | false | experimental, needs `style_memory`. Keep the sentences you finish by person and, when the chat name (Slack or Discord direct message, Teams chat), the To box of an email or a greeting such as `Hi Priya,` shows who you are writing to and there are at least three sentences for that person in this app (five when only a greeting shows who), use them as the examples instead of the latest three. Never guesses a person: no clear name means the usual examples |
| `recent_work` | false | remember text from windows you looked at in the last 45 minutes and use the relevant bits in suggestions, with a label that says where they came from. Windows only for now. Kept in memory, never saved, never sent to a remote server |
| `about_you` | false | use the facts you saved in Settings, About you (your name, role, people you write to, how you sign off) when they match what you are writing, with a label `from About you`. Windows only for now. The facts are stored encrypted on this PC and never sent; not used when `remote_url` points to another computer |
| `long_memory` | false | keep sentences you typed and short notes from windows you used for 30 days (at most 2,000 items, 512 KB), and use the relevant ones in suggestions with a label like `from Outlook: Re: Q3 offsite`. Windows only for now. Encrypted with your Windows account in `memory.bin`, never sent; off when `remote_url` points to another computer |
| `memory_meaning` | false | with `long_memory`, also search memory by meaning: downloads a 31 MB model once (English text) |
| `memory_skip_apps` | [] | apps Memory must not save from, filled by turning off Remember from this app on the Memory page. Turning it off also forgets what was saved from that app |
| `memory_unused_apps` | [] | apps where suggestions must not use Memory, filled by turning off Use memory in this app on the Memory page. Pith still saves from these apps and other apps can still use what was saved from them. Names are matched like `blocked_apps`: case does not matter, and `Outlook`, `outlook.exe` and a full path to it are the same app |
| `check_updates` | true | when Pith starts and then once a day, ask GitHub for a newer release. On a copy installed with `pith-setup.exe` (Windows) Pith downloads the update in the background and applies it the next time you start Pith, or when you choose Update ready in the tray menu; it never restarts by itself. Every other copy, and Linux, shows a notice (a tray balloon on Windows, a desktop notice on Linux) and installs nothing. Switch it off in Settings, General or here and Pith does not contact GitHub by itself and applies nothing it already downloaded. It sends no text and no identifier: one request to `api.github.com` for this repository's releases, and for the installer copy also up to 10 small feed files and the update itself from `github.com`. With it off, a click on Check for updates in the tray only looks and downloads nothing. The time of the last check and the last version announced are kept in `updates.toml` in the data folder |
| `typing_wpm` | 40 | your typing speed, used for the time-saved estimate (1 to 500) |
| `remote_url` | none | use an OpenAI-compatible `/v1/completions` server instead of the local model; `https`, or `http` to this computer |
| `remote_model` | none | the `model` name sent to that server |

## Portable copy

Make a folder named `data` next to `pith.exe` (or next to the `pith` program on Linux) and Pith keeps everything in it: `config.toml`, the `models` folder, `pith.log`, the `onboarded` file and every other file Pith writes, such as the saved sentences, About you facts and Memory. The `data` folder has to be a folder, not a file; without it Pith uses the usual folders. A portable copy does not add the Start menu shortcut, and on Linux it does not write the start-at-login entry. Delete model and data empties the `data` folder but keeps `config.toml`. Moving the `pith.exe` and `data` folder together moves your whole setup. To keep the models somewhere else, set `models_dir`. The copy installed by `pith-setup.exe` ignores a `data` folder, because every update replaces the folder `pith.exe` is in. Scoop and winget update their copies too, so unpack the portable zip into a folder of your own for a portable copy.
