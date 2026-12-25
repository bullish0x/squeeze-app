# AGENTS.md: The Squeeze desktop app

Instructions for coding agents (Claude Code, Codex, Cursor, Antigravity and others) working in this repository.
`CLAUDE.md` points here, so this is the one file to keep up to date.

**This repository is public.** Everything you commit can be read by anyone. Never commit keys, join codes,
`config.json`, logs, machine names, private network addresses, or anything about the hub's private data.

## What this is

One Rust binary, `squeeze`, with a small web UI (`ui/`) for its window, and a separate Android app (`android/`). Members run it to share spare GPU or CPU
time with the Tang Gang pool. It takes work only from the hub at `https://gpu.tanggang.life` and runs AI jobs on the
member's own Ollama. `ON-YOUR-MACHINE.md` lists every other address it reaches. The hub lives in a separate private repository.

| Path | What |
| --- | --- |
| `src/main.rs` | CLI, setup, config, the squeeze loop, Ollama install and model pulls |
| `src/gui.rs` | The window (wry/tao), settings, app menu entries |
| `src/update.rs` | The newer-version check. It reads a version number and downloads nothing |
| `src/lane.rs` | The Ask lane (WebSocket to the hub) |
| `src/pair.rs` | The app's own second Ollama, for one or two jobs at once |
| `src/decide.rs` | Yes/no questions for the small decision model |
| `src/runner.rs` | Optional picture and upscale runners, SHA-256 pinned |
| `src/rapid_ocr.rs` | Optional CPU image text through a pinned helper (see `CPU-OCR.md`) |
| `src/recovery.rs` | Recovery codes for moving to a new computer |
| `ui/` | Window page (`index.html`, `app.js`, `app.css`); `mock.js` lets you open it in a browser |
| `dev/mock_hub.py` | Stand-in hub for local testing |
| `dev/test_*.py` | Tests for the window, its page and the release check |
| `android/` | The Android app, built and signed separately (see its README) |
| `packaging/` | Release build scripts (Mac universal app, Linux) and `check_release.py`, which refuses an incomplete release |
| `.github/workflows/` | `ci.yml` (PRs and main), `release.yml` (only on `v*` tags, makes the draft), `publish.yml` (checks every platform, then publishes) |

## Build and check

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings   # CI fails on any warning
cargo build --locked --no-default-features           # terminal-only build
```

`rust-toolchain.toml` pins Rust; don't change it casually. Linux window builds need
`libwebkit2gtk-4.1-dev libgtk-3-dev`. Try changes against `dev/mock_hub.py` (see CONTRIBUTING.md), never the live hub.

## Rules

- `ON-YOUR-MACHINE.md` must stay true. Any new connection, file, program or default is documented there in the
  same commit.
- Every release carries every platform at that version, Android included, even when its code hasn't changed. Publish
  only through the Publish workflow.
- No incoming connections, no running downloaded code except pinned, hash-checked runners. Job inputs and outputs
  stay in memory.
- Don't open the app as a test and leave it running; close it when you're done. It must not start squeezing on
  its own when opened.
- Words: say "share", never "lend" or "lending". Don't mention other communities by name.
- Colors: orange on clean neutrals with a real dark mode (dark is the default). Never brown, tan, beige,
  burgundy, maroon, or blue.
- Mac builds have an ad-hoc signature and no Apple Developer ID (no paid Apple membership). Mac and Linux install through
  `curl -fsSL https://gpu.tanggang.life/install.sh | sh`, not a zip.

## Versions and releases

- The version number lives in one place: `Cargo.toml`. Releases are git tags `vX.Y.Z` on `main`, and each tag has
  exactly one GitHub release, drafted by `release.yml` and published by `publish.yml`. Never reuse or skip around numbers; never tag a commit that
  isn't on `main`.
- When a release goes out, its files are staged on the hub under that version's own folder, then the hub's `/v1/app`
  answer moves to the same number. Older files stay. The app's update check asks GitHub first and `/v1/app` second.
- Tagging, releasing, and uploading downloads are owner decisions. Ask first.

## Git hygiene

- Work on a short-lived branch, open a pull request into `main`, and delete the branch after it's merged.
- Don't leave uncommitted work behind when you stop. If you can't finish, commit it on your branch, push it, and
  say so.
- Commit messages are plain English and say what changed for members, not just which file.
