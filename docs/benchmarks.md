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
| Binary | one 15 MB exe, no webview, no runtime DLLs; the installer is optional |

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

Right after a space Pith shows a suggestion for about 3 keystrokes in 10, and on the replay its first word is right about 17% of the time. In the middle of a word it shows one far more often and is right 66% of the time. In a real day of use, 402 suggestions were drawn for 966 completions (42%).

## A stricter word-start gate does not fix the word start

`typing_bench` prints how often the first word is right (of the suggestions shown) for three kinds of request: right after a space or punctuation ("word start"), right after a word you finished but before the space ("word finished"), and in the middle of a word. The first two use `min_first_word_logprob`; the third uses `min_word_end_logprob`. `standard`, `warm=true`, 4 threads, the 12 samples played as a person who takes every right suggestion:

| `min_first_word_logprob` | Shown | Keystrokes saved | First word wrong | Word start: shown / first word right | Word finished: shown / right | Mid-word: shown / right |
|---|---|---|---|---|---|---|
| -1.0 (default) | 746 | 43.1% | 43.6% | 77 / 16.9% | 149 / 45.6% | 520 / 65.4% |
| -0.8 | 689 | 41.6% | 40.5% | 62 / 19.4% | 104 / 51.0% | 523 / 66.0% |
| -0.6 | 640 | 40.3% | 36.6% | 41 / 14.6% | 72 / 58.3% | 527 / 67.9% |
| -0.4 | 595 | 38.1% | 33.6% | 24 / 25.0% | 38 / 63.2% | 533 / 68.5% |

Every step costs about 2 points of saved keystrokes, and the word start stays wrong most of the time: it is 6 right out of 24 shown at -0.4. These counts are small, so read them as "no good point", not as a trend. The gate mostly cleans up the word-finished case (45.6% to 63.2%).

The same completions at fixed positions (every second character, `stride=2`, `sweep=true`) take the replay's own path out of the picture. There the word start is right 45% of the time at the default, and the gate moves it slowly while it removes most of the suggestions:

| `min_first_word_logprob` | Keystrokes saved per request | Word start: shown / first word right | Word finished: shown / right |
|---|---|---|---|
| -1.0 (default) | 1.38 | 146 / 45.2% | 100 / 53.0% |
| -0.8 | 1.34 | 101 / 52.5% | 77 / 59.7% |
| -0.6 | 1.28 | 72 / 54.2% | 55 / 67.3% |
| -0.5 | 1.24 | 55 / 56.4% | 45 / 66.7% |
| -0.4 | 1.21 | 46 / 58.7% | 32 / 68.8% |
| -0.3 | 1.20 | 35 / 68.6% | 27 / 74.1% |
| -0.2 | 1.15 | 24 / 70.8% | 16 / 81.2% |

Nothing on either curve doubles the word-start precision at a small cost: the best fixed-position point (-0.3) is 1.5 times as precise, shows 76% fewer word-start suggestions and saves 13% fewer keystrokes. The defaults stay. A second signal was tried on the same completions: how far the model's best first token is ahead of its runner-up (the margin). Keeping only word-start suggestions with a margin of at least 1.0 shows 101 at 53.5% right, the same as the -0.8 gate (101 at 52.5%); a margin of 2.0 shows 50 at 60.0%, the same as -0.4 (46 at 58.7%). It carries no information the log probability does not, so it was not added. The Linux and Windows apps e2e run at these defaults.

The replay was harsher than real typing in one way: after it took the right words of a suggestion, its next request was at the first word the model got wrong, although the app keeps the rest of the suggestion on screen and asks again only after the first key that differs from it. The replay now does the same. With that fixed, the same run (`standard`, `warm=true`, 4 threads, `sweep=true`, 1,483 requests) shows 81 word-start suggestions at the default, 18.5% with the first word right (77 and 16.9% before), 161 word-finished at 47.2% (149 and 45.6%) and 565 mid-word at 65.8% (520 and 65.4%). The tables above were measured before the change. So the repeated question explained little: the first-word accuracy of a 0.6B model at a word start is the limit.

## Dictation

Measured by the `Dictation` workflow on a GitHub Actions `windows-2025` runner (a shared 4-core virtual machine, so a slow laptop is a fair guide). A recording goes through the real app (press, field check, voice trimming, Whisper tiny.en, paste) into a text box.

| What | Result |
|---|---|
| Speech model | Whisper tiny.en, 8-bit, 44 MB download, English only |
| Press to text in the box, 11 s human recording (jfk.wav) | about 2.5 s |
| Same 11 s clip, decode only | 2.4 s, 4.7 times faster than real time |
| 4 s synthetic clips with noise mixed in (15 dB) | 1.7 to 1.9 s each |
| Word error, jfk.wav | 0 % in the app, 5 % with noise added |
| Word error, all 6 noisy clips (jfk.wav and 5 synthetic sentences) | 7.2 % on average (the misses were `three thirty` written as `330` and `startup` as `start-up`) |
| `pith.exe` size | 14.32 MB with dictation, 12.28 MB without (+2.04 MB, release build with thin LTO and symbols stripped) |

## Memory

Memory (long-term, Windows) measured on the replay with `earlier=true`: 7 samples where a sentence you wrote or a window you saw earlier decides what comes next (a date, a price, a hotel, a name), 5 control samples where it must not matter (a lunch invite, an unrelated note, a near miss that shares words with a stored sentence, a travel plan, a Hindi note), and the 14 standard samples. The store holds 19 realistic items plus filler up to the 2,019 item cap. Qwen3-0.6B-Base Q4_K_M, 4 threads, nearby on, release build. Run: `typing_bench <model> 4 nearby=on warm=true earlier=true memory=off|words|meaning fill=2000`.

| Group | Memory | Keystrokes saved | Suggestions shown | Wrong | Wrong first word | Latency p50 / p90 | Memory used in |
|---|---|---|---|---|---|---|---|
| Earlier text matters (7) | off | 34.2% | 186 | 29.6% | 44.6% | 64 / 101 ms | 0 of 362 prompts |
| | words | 46.5% | 165 | 22.4% | 42.4% | 63 / 126 ms | 98 of 303 prompts |
| | meaning | 45.0% | 165 | 29.1% | 49.1% | 64 / 118 ms | 188 of 299 prompts |
| Controls (5) | off | 36.6% | 138 | 29.0% | 48.6% | 62 / 99 ms | 0 of 240 prompts |
| | words | 36.6% | 138 | 29.0% | 48.6% | 62 / 101 ms | 0 of 240 prompts |
| | meaning | 38.9% | 150 | 31.3% | 50.0% | 63 / 112 ms | 154 of 243 prompts |
| 14 standard samples | off | 45.4% | 752 | 24.2% | 43.9% | 68 / 113 ms | 0 of 1,347 prompts |
| | words | 45.0% | 755 | 24.6% | 44.8% | 65 / 108 ms | 99 of 1,351 prompts |

- Memory with word matching (`words`, the default when Memory is on) saves 12 points more keystrokes where earlier text matters and leaves the 5 control samples exactly as they were: nothing was recalled in any of their 240 prompts. The 14 standard samples lose 0.4 points (45.4% to 45.0%) and 4 more suggestions are wrong out of 755: the stored sentences share names with three of them (`work-email` loses 3.3 points, `corrections` 0.9), and nothing else changed. This is the cost of matching words, and it is small.
- Search by meaning (`meaning`, off by default) did not beat word matching: 45.0% against 46.5% where earlier text matters, and it recalls something in 154 of 243 control prompts, with more wrong suggestions (31.3% against 29.0%). Meaning search is therefore off until a replay shows a win. The example that did not work either way is `memory-synonym`, a note that means the same with different words: nothing was recalled, so 46.6% stays 46.6%.
- A stored sentence has to share four words with what you are writing (Recent work needs two). With two, the retrieval probe (`probe=true`) recalled a stored sentence at every position of one standard sample (`bullets`) and at most positions of three others; with three, the replay recalled one in 10.8% of the standard prompts (146 of 1,347, 44.9% saved); with four, in 7.3% (99 of 1,351, 45.0% saved).
- Hindi and mixed text use word matching only. In the Hindi sample 39.8% were saved against 29.6% with Memory off; in the Hinglish sample 36.5% against 9.4%. The Hindi control, where nothing should match, stays at 33.3%.
- Speed, at the 2,000 item cap (2,019 items): finding the items takes 2.4 ms at p50 and 3.4 ms at p90 on the standard samples (0.9 and 1.3 ms on the shorter memory samples), including the 4 word rule and the BM25 score of every item. Indexing 2,019 items with the search model takes 9 ms; with words only, 6 ms. Typing latency did not move on the standard samples (p90 113 ms off, 108 ms on); on the memory samples p90 rose from 101 to 126 ms, the one time the prompt changes when an item is picked.

## Numbers in suggestions

`typing_bench <model> 2 nearby=on earlier=true memory=words warm=true figures=true`, `standard`, 2 threads. 301 requests from the 14 standard samples, the memory samples and 7 more (Hindi, Arabic-Indic, Japanese full-width and Chinese digits, German and Spanish text with numbers, and a numbered list). A suggestion counts as right when the text up to its last digit is what was typed next. A suggestion that holds a number, date, price or time is shown only when the same figure is already in the prompt (what you typed, nearby text or a recalled note) or when the model is very sure (mean log-probability of at least -0.1).

| | Shown | Right | Wrong |
|---|---|---|---|
| Before: every suggestion with a digit | 90 | 33 | 57 |
| After: figure is in the prompt | 9 | 6 | 3 |
| After: figure is not in the prompt, model very sure | 3 | 3 | 0 |
| After: both | 12 | 9 | 3 |
| Hidden by the rule | 78 | 24 | 54 |

Shown suggestions with a number go from 37% right to 75% right, and 54 of the 57 wrong ones are gone, at the cost of 24 right ones. The same table for the floor (`mean >= -0.5, -0.3, -0.2, -0.1, -0.05`) is printed by the bench: -0.5 keeps 45 (19 right, 26 wrong), -0.2 keeps 20 (10 right, 10 wrong), -0.1 keeps 12 (9 right, 3 wrong). The first-word signal gives nearly the same rows, so the mean is used. A variant that cut the suggestion back to the words before the figure kept 3 suggestions and none was right, so the whole suggestion is dropped. List numbering (`figures-steps`: 3 shown, 3 right) and a fact copied from a recalled note (`memory-contract`: 1 shown, 1 right) are untouched. Digits in other scripts are covered: of the Hindi, Arabic-Indic and Chinese suggestions with digits, 18 were hidden and none was shown; Japanese full-width digits showed 1 and hid 1; German showed 1. The force key shows the best guess as before. Total keystrokes saved on the whole replay: 44.5%.

## Replies

`typing_bench <model> 2 reply=true nearby=on`, `standard`, 2 threads: 30 incoming messages (8 English, 5 German, 5 Spanish, 4 Hindi, 4 Japanese, 4 Chinese) with the reply asked for once each. Before the checks every reply the model gave was shown (30 of 30). Now a reply is dropped when it is cut off at the length limit, repeats a sentence or a run of words, starts with a list number, a bullet or a form label from the box, holds a `[placeholder]`, is written in another script than the message, copies the message, or holds a number, date or time that is neither in the message nor in a recalled note.

| | Shown | Dropped | Why dropped |
|---|---|---|---|
| Before | 30 | 0 | |
| After | 10 (33%) | 20 | 6 copied the message, 5 other script, 3 looped, 2 form label, 2 invented figure, 1 placeholder, 1 cut off |

The 0.6B base model is a weak replier, so most of what it writes is not fit to show, and showing nothing is better than showing that. Per language shown: English 3 of 8, German 2 of 5, Spanish 3 of 5, Hindi 0 of 4, Japanese 1 of 4, Chinese 1 of 4. A reply ends at the first blank line after a full sentence and at the first line that repeats a label from the box (`Subject:`, `To:`), because the model then goes on with an unrelated text; only the first part is kept and checked. What is not caught: a reply in another language that uses the same script (English to a German message), and a reply that claims something you did. A reply with no recalled source is labelled `draft, read it before you send it`. Confidence does not separate good replies from bad ones on this set (the 10 shown have a mean log-probability from -1.29 to -0.20, the 20 dropped ones from -1.78 to -0.14), so replies get no confidence floor.

Three prompt changes were tried to stop replies that claim things and to keep the language, and none was ported. A neutral lead ("a short reply that only acknowledges the message and promises nothing") gave 15 shown of 30, but the model wrote about the instruction ("I'm sorry, but I cannot make a short reply...", "A short reply that only acknowledges the message and promises nothing:") and put its reply in quotes. Three worked examples gave 22 shown of 30, but the model copied them: English and Chinese messages got "Danke für die Nachricht. Ich melde mich bald bei Ihnen." and "Gracias por avisar. Te confirmo pronto." Both together gave 18 of 30 with the same copying. `reply_variant=0..3` runs each.

## Tone per person did not help on the replay

`typing_bench tone=true people=false|true only=tone- warm=true`, `standard`, 4 threads: three samples (about 260 characters each), the same mixed global style in both runs (casual and formal sentences interleaved, 40 each) and, for `people=true`, the same sentences filed under two people. `tone-friend` is a casual chat with Priya, `tone-manager` a formal message to Alicia, `tone-control` a message to a channel where no person is found. The person comes from the chat title and the greeting.

| | Keystrokes saved | Shown | Wrong | First word wrong |
|---|---|---|---|---|
| `tone-friend`, off | 38.7% | 61 | 11 | 45.9% |
| `tone-friend`, on | 38.3% | 63 | 14 | 47.6% |
| `tone-manager`, off | 55.7% | 62 | 15 | 43.5% |
| `tone-manager`, on | 53.6% | 56 | 10 | 35.7% |
| `tone-control`, off | 39.5% | 36 | 5 | 27.8% |
| `tone-control`, on | 39.5% | 37 | 6 | 29.7% |
| All three, off | 45.8% | 159 | 31 | 40.9% |
| All three, on | 44.8% | 156 | 30 | 39.1% |

Off twice gave the same numbers, so the replay is repeatable. The control played alone gives the same suggestions on and off; in the full run it moves by one suggestion because the previous sample leaves a different prompt in the model's cache. Person examples change the prompt (the friend and manager rows move), but the saved keystrokes go down by a point and the first word is wrong 2 points less, which is inside what 150 suggestions can show. It does not help, so `people_memory` ships off and is marked experimental. A 0.6B base model copies words from nearby text far better than it copies a tone from three short sentences.

## Per model

| `model` | File | Download | RAM loaded | Median / p90 per keystroke | Keystrokes saved | Wrong | Notes |
|---|---|---|---|---|---|---|---|
| `standard` | Qwen3-0.6B-Base Q4_K_M | 397 MB | ~590 MB | 83 / 169 ms | 43% | 44% | multilingual, the common choice |
| `large` | Qwen3-1.7B-Base Q4_K_M | 1107 MB | ~1270 MB | 221 / 472 ms | 48% | 46% | multilingual, saves the most typing, about 2.7 times slower; not more accurate than standard |

Measured with `typing_bench warm=true` on the same laptop (4 threads, 8 logical cores, 16 GB; 1,400 to 1,500 keystrokes over 12 samples). RAM is the peak private memory of the process while loaded. Latency depends on your CPU, so read the milliseconds as relative.

### Every model, same machine

The Speed and Accuracy bars in Settings, Model come from this table. The `Model bench` workflow runs `typing_bench <model>` for every model on one GitHub `windows-2025` runner with 4 threads (`MEASURED_THREADS`) and the same 12 samples, so the numbers compare models with each other; they are not the laptop numbers above. "Right" is the share of shown suggestions whose first word is the next word typed.

| `model` | Median / p90 per keystroke | Right | Keystrokes saved | Load | Speed | Accuracy |
|---|---|---|---|---|---|---|
| `granite4-350m` | 30 / 53 ms | 55% | 42% | 0.3 s | Very fast | Fewer mistakes |
| `small` | 44 / 91 ms | 51% | 40% | 0.2 s | Very fast | Some mistakes |
| `standard` | 44 / 74 ms | 57% | 42% | 0.6 s | Very fast | Fewer mistakes |
| `large` | 98 / 184 ms | 56% | 48% | 1.0 s | Fast | Fewer mistakes |
| `lfm2.5-350m` | 185 / 643 ms | 43% | 43% | 0.4 s | Moderate | Most mistakes |
| `qwen3.5-0.8b` | 377 / 1354 ms | 59% | 44% | 0.9 s | Slow | Fewer mistakes |
| `lfm2.5-1.2b` | 593 / 1963 ms | 55% | 46% | 1.0 s | Slow | Fewer mistakes |
| `qwen3.5-2b` | 162 / 228 ms | 62% | 50% | 1.3 s | Moderate | Fewest mistakes |

Bars, from `SPEED_CUTOFFS_MS` and `ACCURACY_CUTOFFS_PCT` in `crates/core/src/config/catalog.rs`: one Speed bar for each of 600, 300, 150 and 60 ms the median beats, and one Accuracy bar for each of 45, 50, 55 and 60% right it reaches. The Accuracy words compare the models with each other; even the best one is wrong about a third of the time.

The run measured eight models, and Pith dropped four of them because a kept model does the job better: `granite4-350m` is faster, more accurate and saves more than `small` (SmolLM2 360M), and is 6 times faster and 12 points more accurate than `lfm2.5-350m`, which saves 1 point more. `large` is faster, more accurate and saves more than `lfm2.5-1.2b`, and is 3 times faster than `qwen3.5-0.8b` and saves 4 points more, though it is 3 points less accurate. Their ids still load: `small` and `lfm2.5-350m` as `granite4-350m`, `lfm2.5-1.2b` as `standard` and `qwen3.5-0.8b` as `large`, the kept model closest in memory. In that run the LFM2.5 and Qwen3.5 models read a median of 43 to 50 tokens per keystroke where the others read 1, which is why they were slower at the same size (run 47625493660, 2026-12-06). Pith now keeps a saved copy of their state a few words back, so `qwen3.5-2b` reads a median of 5 and went from 837 to 162 ms. The four kept models were measured again in run 50779914864, 2026-12-21, and the dropped rows are from the first run.

Pith recommends only `granite4-350m`, `standard` or `large` on its own.

Pith recommends a model from the memory and logical cores it finds: `large` with at least 13.2 GB of RAM and 12 cores, `standard` with at least 5.6 GB and 4 cores, `granite4-350m` otherwise. Until you choose one in Settings, Pith uses the recommendation.
