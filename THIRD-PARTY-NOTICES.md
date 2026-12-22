# Third-party notices

Pith is GPL-3.0 (see [LICENSE](LICENSE)). This page covers what is not an ordinary Rust crate: the llama.cpp engine, the models Pith downloads and the work Pith's dictation follows. The Rust crates compiled into a build, each with its licence text, are listed by `packaging/third-party-licenses.py`, which reads `Cargo.lock` through `cargo metadata` (`python packaging/third-party-licenses.py --target <triple> --output THIRD-PARTY-LICENSES.txt`; it needs Python 3 and Cargo, and nothing else). `cargo deny` (see `deny.toml`) only checks that each licence is on the allow list; it does not write notices.

## llama.cpp

Pith links llama.cpp statically into every build. It is the engine behind every suggestion, and it comes through the `llama-cpp-2` and `llama-cpp-sys-2` crates (MIT OR Apache-2.0), which carry the llama.cpp source. llama.cpp is MIT licensed, and its notice is kept here:

```
MIT License

Copyright (c) 2023-2026 The ggml authors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Source: https://github.com/ggml-org/llama.cpp

## Language models

Pith does not ship a language model. It downloads one, pinned and SHA-256 checked, from Hugging Face: Granite 4.0 350M by IBM, Qwen3 0.6B and 1.7B and Qwen3.5 2B by Alibaba Qwen, all Apache 2.0, in the Q4_K_M GGUF form published by `ibm-granite` and `mradermacher` (see `crates/core/src/config/catalog.rs` for the exact files).

## Search model

Search by meaning (Memory, off until you turn it on) uses `minishlab/blink-8M`, a static embedding model by Minish, MIT licence according to its Hugging Face page. Pith does not ship it: it downloads it, pinned and SHA-256 checked, when you turn the feature on. Pith runs it with its own code, which follows the MIT licensed `model2vec-rs` crate. Minish asks that the [Model2Vec](https://github.com/MinishLab/model2vec) repository is cited when its models are used.

## Handy

The voice-activity trimming in `crates/infer/src/dictation/vad.rs` follows the method of Handy's `SmoothedVad` (a short onset, a pre-roll kept before the first voiced frame and a hangover kept after the last one, with the 60 ms, 450 ms and 450 ms values and the 0.5 Earshot threshold). Handy also guided how Pith treats hold-to-talk with a tap that locks the recording, and unloading the speech model when it has been idle. The code in Pith is a new, shorter implementation for a batch of samples, not a copy of Handy's streaming code. Handy is MIT licensed, and its notice is kept here:

```
MIT License

Copyright (c) 2025 CJ Pais

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Source: https://github.com/cjpais/Handy

## Earshot

`earshot` (MIT OR Apache-2.0), a pure Rust voice-activity detector, is linked into `pith.exe` to find where speech starts and stops.

## Whisper tiny.en

The speech model is OpenAI's Whisper tiny.en (MIT licence), in the 8-bit GGUF form published by `lmz/candle-whisper` on Hugging Face, with its `config` and `tokenizer` files. Pith does not ship it: it downloads it, pinned and SHA-256 checked, when you turn on Dictation. The model runs through the `candle` crates (MIT OR Apache-2.0).
