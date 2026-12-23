# How it works

## Windows

- **Reads text** through Windows UI Automation on a background thread with 250 ms timeouts, so a hung app never freezes Pith. Text, caret and selection are read fresh every time; only the font is kept for 2 seconds. A field that nothing touches is re-read once per second, not four times. Scintilla editors (Notepad++) are read up to the caret plus a short tail, not the whole document.
- **Notices typing** through WinEvents (focus, value, caret, window move and resize), not an always-on keyboard hook. Switching or minimizing the window hides the suggestion at once; scrolling under a still caret is caught by a short caret check after any input that did not move the mouse. The caret moves between reads are counted, so letters that arrive in one lump from a slow app still count as typed, while a paste (one move) does not. Moves can arrive a little late, so the count may even out over the next 20 reads, give or take 8 letters; nothing is remembered until it does.
- **Captures the accept keys and Esc** with `RegisterHotKey` only while a suggestion is visible, and releases them right after. Right at a caret that is not at the end of the text goes to the app untouched.
- **Keeps keys in order after an accept.** Between the accept key and the moment the pasted text has landed, a short-lived low-level keyboard hook (`input/hold.rs`) holds back keys typed in that gap and replays them, in order, with `SendInput` once the text is in. The replayed keys carry a marker so the hook ignores them. The hook is installed on demand, passes everything on unchanged outside that gap, and is removed when the last pending accept or spelling fix finishes or after one second for each accept and three seconds in total at most (a Windows hook that is slow is removed by Windows without notice, so the callback only queues). If keys were already given back before the paste ran, the paste is dropped rather than landing out of order. Tab then Enter in a chat app therefore sends the whole message.
- **Leaves Tab alone where it moves on.** The reader asks the control about itself (`field/shape.rs`): dialogs, native edit controls without `ES_MULTILINE`, web inputs that are not ARIA multiline, and cells, rows and list items are single-line places where Tab and Shift+Tab move focus. There Pith registers no Tab hotkey; the other accept key (Ctrl+Right by default) works and the key hint shows it. Multi-line boxes, including chat composers one line high, keep Tab.
- **Keeps the suggestion inside the text box.** The text box rectangle comes from the control (UI Automation bounds, narrowed to the text column), not from the window; the suggestion wraps at its edge.
- **Notices an accept the app ignored.** After an insert the engine waits for the text to show up in a fresh read; if it has not appeared within 1.5 seconds the accept is not counted and one notice per app is shown. After you undo an accept the same suggestion is not offered again until you type something.
- **Draws** the suggestion in a click-through, non-activating layered window, in the field's own font and text colour at reduced opacity.
- **Predicts** with llama.cpp in-process. The KV cache is reused across keystrokes. A half-typed word is removed from the prompt and forced as the start of the generation, so the suggestion finishes the word. Low-confidence suggestions are dropped.
- **Checks spelling** of the word you just finished through the Windows Spell Checking API on its own thread, in the language of your keyboard layout. A correction takes the place of the completion for that word; the completion waits for the answer and is never delayed past its normal pause. Applying it selects the word with UI Automation, re-reads it and pastes the fix.
- **Remembers recent windows** (opt-in) on a separate thread: when a window has been in front for about 3 seconds and you are not typing, it reads the visible text through UI Automation and hands it to the engine, which keeps short snippets in memory for 45 minutes and ranks them with BM25 against the sentence you are writing. The one or two best go into the prompt and the suggestion shows its source.
- **Knows who you are** (opt-in): a short list of facts you typed or imported, encrypted with DPAPI, joins the recent-work lines as always-available candidates for the same BM25 match, and a narrow rule puts the saved name after a closing line you typed. A small tracker counts how you end messages from text you typed, in memory only, and offers to keep it after three.
- **Dictates** (opt-in) with a speech model that runs in-process on the CPU (Whisper tiny.en, 8-bit, through the `candle` crates, no second copy of ggml next to llama.cpp). Holding the dictation key is seen through `RegisterHotKey` (the press) and a 25 ms `GetAsyncKeyState` check of that one key and Esc (the release). Pith first reads the focused box and refuses a password field, a blocked app or a pause, then opens the default microphone with WASAPI at 16 kHz mono, records until you let go (at most 60 s), writes the words on a worker thread and inserts them through the same paste path as an accepted suggestion. The recording lives in one `Vec<f32>` that is zeroed after use. The Listening label is a layered window excluded from screen capture (`WDA_EXCLUDEFROMCAPTURE`). A test hook, `Options.audio`, swaps the microphone for a WAV file so the same pipeline can be run in CI.
- **Skips** password fields, IME composition, selections, text after the caret on the same line (unless it is only closing punctuation, which shows in the pill), terminals, password managers, sign-in screens and, until you allow them, code editors.
- **Re-reads the field** when you press an accept key or Esc, and acts only if the suggestion still fits what is on screen.

```
crates/core      engine, config, policy, placement, stats (platform-free, unit-tested)
crates/infer     llama.cpp session, worker thread, model download, remote backend, speech-to-text
crates/shell     the app loop that Linux and macOS share (commands, effects, keyboard, style, frames), and the host seam they implement
crates/windows   UI Automation, WinEvents, overlay, pill, hotkeys, tray, settings, onboarding
crates/linux     AT-SPI reader, X11 and Wayland overlays and key grabs, insertion, event loop
crates/macos     Accessibility API reader, overlay, paste, event tap, menu bar item (Apple silicon)
crates/app       pith.exe on Windows, pith on Linux and macOS
```

## Build and test

Needs Rust (MSVC toolchain), CMake and libclang. Without system installs: `pip install --user cmake libclang`, put the CMake `bin` on `PATH`, and point `LIBCLANG_PATH` at the `clang/native` folder of the libclang package. `.cargo/config.toml` links the C runtime statically, so the exe runs on a clean Windows install.

```
cargo build --release
cargo test --workspace
cargo clippy --workspace --all-targets --features pith-windows/testing -- -D warnings
cargo run --release -p pith-infer --example typing_bench -- path\to\model.gguf 4
cargo run --release -p pith-windows --example e2e --features testing -- path\to\model.gguf .
cargo run --release -p pith-windows --example ui_shots --features testing
```

- `typing_bench` replays realistic typing keystroke by keystroke and reports latency, cache reuse and how often the suggestion matches what was typed next. The MID-LINE row replays text typed before closing punctuation and is kept out of TOTAL. `trace=<file>` writes one line for every request (text, tokens, stop reason, log-probabilities), so two builds can be compared request by request.
- `e2e` drives the whole app against its own RichEdit windows through window messages, so it never sends keystrokes to other apps. It covers long documents, several scripts, accept chains, stale keys, Esc, typo fixes, selections, password fields, text and punctuation after the caret, pause, field switching, the fallback pill, overlay geometry and memory. `PITH_E2E_ONLY=<name>` runs matching scenarios (an empty value runs the default set), `PITH_E2E_SHARD=<index>/<count>` runs every count-th scenario of that set, `PITH_IDLE_UNLOAD=<secs>` adds the unload and reload scenario, `PITH_E2E_INSERT_LAG_MS=<ms>` delays insertion like a real paste and `PITH_E2E_TRACE=1` prints every action.
- `apps` runs the whole app against real Chrome, Edge, Electron and Notepad on a GitHub Actions Windows runner (workflow `Apps`, weekly or by hand) and reports, per app and field, whether Pith reads the text and caret, shows a suggestion and inserts it on Tab. It sends real keystrokes and mouse clicks, so it refuses to start unless it runs on a GitHub-hosted runner with `--ci-runner`, and is never meant for a desktop in use. Firefox is not covered: it shows no page under the limited token the harness has to use, and Pith skips elevated apps.
- `dictation` runs the whole app with a WAV file instead of the microphone: it turns Dictation on, waits for the model download, posts the dictation key press to Pith's control window and checks the words that arrive in a fixture text box (word error rate, one undo step, a space after a word, nothing in a password box, the indicator hidden from capture, no audio or text on disk). The `Dictation` workflow runs it on a Windows runner, once with the network and once with the network blocked by the firewall, and builds `pith.exe` on the branch and on master, then writes both sizes and the difference to the run summary. It reports the change and does not fail on it. It posts hotkey messages to a window of its own process, so it sends no keystrokes to other apps.
- `flicker` (the `Flicker` workflow, by hand) opens the settings and welcome windows, and live scenarios, while a sampler watches the screen, and reports flashes and repaint counts per scenario.
- `fetch_check` (`pith-infer`) downloads one file with the model downloader from a URL, size and SHA-256 you give it, and prints the time. `speech` (`pith-infer`) transcribes a WAV file with the speech model; `dictation` above is the end-to-end version of it.
- `brand_assets` renders the app and tray icons, at each size Windows asks for, to PNGs in `target/brand-shots`. `settings_host` opens the settings window on its own, without the app, and with `--time <rounds>` prints the cost of a full repaint of each page.
- `ui_shots` renders the settings pages (top and end of each), the welcome window, the overlay with its source chip and the control states, light and dark, to PNGs in `target/ui-shots`. Run the `UI shots` workflow to get them as an artifact from a CI runner instead of your own desktop.

### GPU inference

Build with `cargo build --locked --release -p pith --features vulkan` to enable the GPU runtime for local text suggestions. The build needs Vulkan development libraries, `glslc` and SPIRV-Headers. On Windows, set `VULKAN_SDK` and use Ninja from a Visual Studio Developer PowerShell (`$env:CMAKE_GENERATOR = 'Ninja'`). Use a short `CARGO_TARGET_DIR` path if the nested shader build exceeds Windows path limits. Running the GPU build requires a Vulkan loader and a compatible graphics driver.

On Windows, choose CPU or GPU in Settings → Model → Performance. Pith reloads the local model when the choice changes. The same setting is `inference_runtime` in `config.toml`. The GPU build uses the CPU if GPU initialization, model load, or initial context creation fails.

On macOS, `--features metal` builds the GPU runtime on Metal and needs no extra libraries.

To compare the runtimes with a local model, run `cargo run --locked --release -p pith-infer --features vulkan --example typing_bench -- path/to/model.gguf 4 inference_runtime=gpu`. Use `inference_runtime=cpu` for the CPU baseline.

## Roadmap

- Tested support for Chrome, Edge, Slack, Teams, Outlook, Word and WhatsApp
- Suggestions before words in the middle of a line, which needs a model that reads what follows the caret
- Snippets and per-site rules
- Several candidates to choose from
- Code signing, once a provider accepts Pith (see [code-signing.md](code-signing.md))
- A tested, published macOS build (the app builds and runs in CI, but no release ships it yet)
- Linux support that is no longer experimental
