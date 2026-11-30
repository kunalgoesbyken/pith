# Numbers

i5-9300H laptop, CPU only, 4 threads, `standard` model. Latency and accuracy come from `typing_bench` replaying 12 samples in 9 languages (English email, chat and Slack, German, Spanish, Hindi, Japanese, Chinese, lists, numbers and URLs, edits, a long document). Memory comes from `e2e`.

| | |
|---|---|
| Model work per keystroke while typing | median 83 ms, p90 169 ms, plus the 120 ms pause detection |
| First suggestion in a field you just opened | 40-150 ms: Pith reads the field and loads the model when you click into it, not on your first keystroke |
| Keystrokes saved if every right suggestion is accepted | 43% |
| Shown suggestions whose first word is wrong | 44% |
| RAM with the model loaded | ~600 MB |
| RAM idle | ~60 MB; the model unloads after 5 minutes idle |
| Binary | one 8 MB exe, no webview, no installer, no runtime DLLs |

Per sample (`standard`, offline replay; "saved" assumes every right suggestion is accepted, "wrong" is the share of shown suggestions whose first word is not the next word typed):

| Sample | Saved | Wrong | p50 | p90 |
|---|---|---|---|---|
| English work email | 40% | 34% | 82 ms | 122 ms |
| English casual chat | 39% | 41% | 62 ms | 100 ms |
| English Slack | 37% | 44% | 73 ms | 125 ms |
| English bullet lists | 47% | 27% | 75 ms | 120 ms |
| English with numbers and URLs | 28% | 62% | 112 ms | 296 ms |
| English with corrections | 64% | 39% | 81 ms | 167 ms |
| English long document | 47% | 42% | 80 ms | 155 ms |
| German | 46% | 44% | 89 ms | 147 ms |
| Spanish | 52% | 40% | 80 ms | 143 ms |
| Hindi | 31% | 62% | 164 ms | 373 ms |
| Japanese | 46% | 37% | 106 ms | 208 ms |
| Chinese | 14% | 33% | 90 ms | 152 ms |

Wrong suggestions cannot reach zero: the model predicts, and a model that is never wrong never speaks. Pith speaks when the model is fairly sure, not only when it is nearly certain, because the stricter setting it used before (`min_first_word_logprob` -0.2, `min_word_end_logprob` -0.6) showed a suggestion on 31% of keystrokes and almost never at the start of a word: in a live Notepad test, typing one word at a time with a pause after each, it showed one suggestion in a sentence. The thresholds now are -1.0 and -1.2. Compared with the old ones on the same replay, they show 65% more suggestions (746 against 452) and save 43% of keystrokes instead of 33%, and the share with a wrong first word goes from 21% to 44%. A wrong suggestion costs you nothing but a glance: keep typing and it goes away. Suggestions → Fewer in Settings trades that back for more silence; More does the opposite.

How Pith decides to speak:
- **The next word** (after a space, or right after a word you finished) is shown only when the model is confident in it (`min_first_word_logprob`, -1.0). This is the hardest guess and the main lever for how often Pith speaks.
- **The rest of a word you are typing** is shown when the model is confident in it among the words that start with your letters (`min_word_end_logprob`, -1.2). After one or two letters many words fit, so Pith waits for more.
- **Your letters are matched the way the model reads text.** The part of the word you typed is split into the model's usual pieces and the next piece must cover the rest of it, so the model never has to spell your word letter by letter (which made it guess odd endings like "that" -> "thats").
- **Stopping early.** A suggestion ends at the first later token the model is unsure of (`min_continue_logprob`), so it stops before it starts guessing.
- **Ignored suggestions.** Each suggestion you type past without taking moves the confidence thresholds 10% closer to 0 for that app, up to three steps (30%), so a threshold never reaches 0 and Pith never goes silent from this alone; taking one resets it. After 12 in a row Pith pauses in that app until you resume it from the tray.
- **When you ask.** The force-trigger key always shows the model's best guess, since you asked for one.
- **Too little text.** Nothing is suggested until there are 12 characters of text to go on (`min_context_chars`).
- **Scripts without spaces.** Chinese, Japanese, Thai, Lao, Khmer and Myanmar always need a confident first word.

The Suggestions setting in Settings moves these thresholds together (`typing_bench`, `standard`, same replay; the last row is the old default for comparison):

| Setting | First word | Rest of word | Text before the first suggestion | Shown | Keystrokes saved | First word wrong |
|---|---|---|---|---|---|---|
| Fewer | -0.2 | -0.4 | 24 characters | 389 | 30% | 17% |
| Normal (default) | -1.0 | -1.2 | 12 characters | 746 | 43% | 44% |
| More | -1.5 | -1.5 | 6 characters | 926 | 47% | 53% |
| Old default | -0.2 | -0.6 | 12 characters | 452 | 33% | 21% |

The text-before-the-first-suggestion column is not part of the replay, which starts after 12 characters.

## Tab keeps a phrase or everything

`typing_bench tab_accepts=all` and `tab_accepts=phrase` replay the same 12 samples with a person who only uses Tab: they press it when the first word of what Tab would insert is right, keep what matches, and delete what does not (one keystroke per wrong character). `standard`, `warm=true`, 4 threads, before the show-more change to how often suggestions are shown.

| `tab_accepts` | Keystrokes saved | Tab presses | Wrong characters inserted | First word wrong | Model work per keystroke p50 / p90 |
|---|---|---|---|---|---|
| `all` | 43.2% | 416 | 30 | 43.5% | 75 / 130 ms |
| `phrase` | 43.2% | 416 | 20 | 43.6% | 79 / 141 ms |

The suggestions Pith shows today are short (about two tokens on average), so a phrase and the whole suggestion are the same text almost every time and the two rows only differ by 10 wrong characters. The difference grows with longer, less certain suggestions. With `max_words=10 max_tokens=27 min_continue=-2.5`, `all` inserts 3,871 wrong characters and `phrase` 3,552, with the same keystrokes saved (49.5%) and 304 against 306 Tab presses. `phrase` was never worse on these runs, so it is the default. The latency difference is run to run noise: both modes ask the model the same questions, and the same number of prompt tokens is evaluated.

## Where completions go

`typing_bench` also prints how each completion ended and how many of those Pith showed (`standard`, same replay, 1,486 completions):

| Ended because | Completions | Shown |
|---|---|---|
| The next word was not sure enough (`min_continue_logprob`) | 1,378 | 762 |
| End of sentence | 53 | 42 |
| Line break | 48 | 8 |
| Word limit | 2 | 2 |
| End of text | 5 | 0 |

Stopping early does not hide suggestions: 762 of the 1,378 completions that stopped there (55%) were shown. A suggestion is held back by the confidence rule above, not by where it stopped. Keeping the last word of a suggestion when the model stopped right after it, instead of dropping it, showed the same number of suggestions (1,070 against 1,071 on a fixed replay) and made more of them partly wrong, so Pith still drops it.

Right after a space Pith shows a suggestion for about 3 keystrokes in 10, and its first word is right about 17% of the time. In the middle of a word it shows one far more often and is right 66% of the time. In a real day of use, 402 suggestions were drawn for 966 completions (42%).

## Per model

| `model` | File | Download | RAM loaded | Median / p90 per keystroke | Keystrokes saved | Wrong | Notes |
|---|---|---|---|---|---|---|---|
| `small` | SmolLM2-360M Q4_K_M | 271 MB | ~370 MB | 59 / 129 ms | 40% | 51% | English-focused, loads in about 0.2 s |
| `standard` | Qwen3-0.6B-Base Q4_K_M | 397 MB | ~590 MB | 83 / 169 ms | 43% | 44% | multilingual, the common choice |
| `large` | Qwen3-1.7B-Base Q4_K_M | 1107 MB | ~1270 MB | 221 / 472 ms | 48% | 46% | multilingual, saves the most typing, about 2.7 times slower; not more accurate than standard |

Measured with `typing_bench warm=true` on the same laptop (4 threads, 8 logical cores, 16 GB; 1,400 to 1,500 keystrokes over 12 samples). RAM is the peak private memory of the process while loaded. Latency depends on your CPU, so read the milliseconds as relative.

Pith recommends a model from the memory and logical cores it finds: `large` with at least 13.2 GB of RAM and 12 cores, `standard` with at least 5.6 GB and 4 cores, `small` otherwise. Until you choose one in Settings, Pith uses the recommendation.
