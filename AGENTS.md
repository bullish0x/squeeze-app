# AGENTS.md: The Squeeze desktop app

Instructions for coding agents (Claude Code, Codex, Cursor, Antigravity and others) working in this repository.
`CLAUDE.md` points here, so this is the one file to keep up to date.

**This repository is public.** Everything you commit can be read by anyone. Never commit keys, join codes,
`config.json`, logs, machine names, private network addresses, or anything about the hub's private data.

## What this is

One Rust binary, `squeeze`, with a small web UI (`ui/`) for its window. Members run it to share spare GPU or CPU
time with the Tang Gang pool. It talks only to the hub at `https://gpu.tanggang.life` (outgoing HTTPS/WSS only)
and to the member's own Ollama. The hub lives in a separate private repository.

| Path | What |
| --- | --- |
| `src/main.rs` | CLI, setup, config, the squeeze loop, Ollama install and model pulls |
| `src/gui.rs` | The window (wry/tao), update check, settings |
| `src/lane.rs` | The Ask lane (WebSocket to the hub) |
| `src/runner.rs` | Optional picture and upscale runners, SHA-256 pinned |
| `ui/` | Window page (`index.html`, `app.js`, `app.css`); `mock.js` lets you open it in a browser |
| `dev/mock_hub.py` | Stand-in hub for local testing |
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
- Mac builds are unsigned (no paid Apple membership). Mac and Linux install through
  `curl -fsSL https://gpu.tanggang.life/install.sh | sh`, not a zip.

## Versions and releases

- The version number lives in one place: `Cargo.toml`. Releases are git tags `vX.Y.Z` on `main`, and each tag has
  exactly one GitHub release built by `release.yml`. Never reuse or skip around numbers; never tag a commit that
  isn't on `main`.
- When a release goes out, the hub's `/v1/app` answer is bumped to the same number in the hub repository, and the
  hub's downloads are replaced with that release's files. The app's update check compares against that answer.
- Tagging, releasing, and uploading downloads are owner decisions. Ask first.

## Git hygiene

- Work on a short-lived branch, open a pull request into `main`, and delete the branch after it's merged.
- Don't leave uncommitted work behind when you stop. If you can't finish, commit it on your branch, push it, and
  say so.
- Commit messages are plain English and say what changed for members, not just which file.
