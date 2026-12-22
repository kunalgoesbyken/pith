# Contributing to Pith

Thanks for helping. This page gets you from a clone to a running Pith and a pull request.

## Taking an issue

1. Pick an open issue labelled [`help wanted`](https://github.com/kunalgoesbyken/pith/labels/help%20wanted).
2. Comment `/take` and a sentence or two on how you would do it. For your first contribution a maintainer reads your plan and assigns you. After your first merged pull request, `/take` assigns you at once.
3. Open the pull request with `Closes #123` in it. A draft is fine.

The limits, so that everyone finds something to work on:

- Two issues at a time, and four after three merged pull requests. An issue stops counting once your pull request for it is open.
- Three open pull requests at a time.
- After a week without news you get a reminder. If there is no reply or pull request for three more days, the issue becomes free again.

Comment `/drop` to give an issue back.

If you want to change something that has no issue yet, open one first and say what you plan to do. Questions and ideas go in [Discussions](https://github.com/kunalgoesbyken/pith/discussions). Security problems go through [SECURITY.md](SECURITY.md), not a public issue.

## What a good pull request looks like

- It solves one issue and changes nothing else.
- You ran the change yourself and say under "How I checked it" what you ran and what you saw. For a visible change, add a screenshot.
- You can explain every line in your own words when a reviewer asks.

Use any tools you like, AI included. The rules above stay the same: you read, understood and ran what you send. A pull request that was clearly never run, does not match its issue or answers review questions with pasted output is closed without a full review. Please do not let a bot claim issues or open pull requests for you.

## What you need

- [rustup](https://rustup.rs). It installs the Rust version pinned in `rust-toolchain.toml` on the first build. Without rustup, use Rust 1.95 or newer. On Windows use the MSVC toolchain.
- CMake and libclang, because Pith compiles llama.cpp. The exact steps for each system, including how to get them without a system install, are in [Build and test](docs/architecture.md#build-and-test). On Ubuntu and Debian CI uses `build-essential cmake pkg-config clang libclang-dev`.

## Build and run

```
cargo build --release -p pith
cargo run --release -p pith
```

On Linux start it with `cargo run --release -p pith -- --allow-accessibility`, and read [docs/linux.md](docs/linux.md) for your desktop first.

What gets downloaded:

- The first build downloads the crates and compiles llama.cpp. It takes several minutes (a CI runner needs about 10) and the `target` folder grows large. Later builds only rebuild what you changed.
- The first run downloads one model from Hugging Face, between 237 MB and 1.3 GB depending on your RAM and cores, and checks it against a SHA-256. If you already have a GGUF file, `cargo run --release -p pith -- --model path/to/model.gguf` skips the download.

## Keep your own settings untouched

Create a folder named `data` next to the program you built and Pith keeps its settings, models and logs in it, not in your real profile. After a release build:

```
mkdir target/release/data
cargo run --release -p pith
```

Deleting that folder resets everything. The details are in [docs/config.md](docs/config.md#portable-copy).

## Before you open a pull request

Run what CI runs. On Windows, from `.github/workflows/ci.yml`:

```
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --features pith-windows/testing -- -D warnings
cargo clippy --locked --workspace --lib --bins -- -D clippy::unwrap_used
cargo test --locked --workspace
```

For Linux changes, `.github/workflows/linux.yml` also runs:

```
cargo clippy --locked -p pith -p pith-linux -p pith-shell --all-targets -- -D warnings
```

Pith does not grow by unit tests. Prove a change by running Pith and showing it work: the end-to-end programs in [docs/architecture.md](docs/architecture.md#build-and-test) and the scripts in `crates/linux/e2e` drive the real app. Say in the pull request what you ran and what you saw. Only change an existing test when it checks the old behaviour.

## Changelog

Every change a user can notice gets one line under `## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md), in the section that fits (Added, Changed, Fixed). Start it with the platform when it is not for all of them (`Windows:`, `Linux:`), and write what the user sees in plain words, not what the code does. Skip the line for changes nobody can see, such as docs or CI.

## Style

Match the code around yours. The code has no comments, so explain a change in the pull request, not in the source. Keep changes small and in one place. Write docs and messages in plain, short sentences.
