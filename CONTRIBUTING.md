# Contributing

Thanks for helping squeeze. Bug fixes, better support for more graphics cards and systems, clearer wording, and
fixes to the docs are all welcome.

## How changes get in

1. Open an issue first for anything bigger than a small fix, so we can agree on the approach.
2. Fork, make the change on a branch, and open a pull request.
3. CI runs the tests and Clippy on Windows, macOS and Linux. A maintainer reviews every change before it's
   merged, and only maintainers make releases.

By sending a pull request you agree that your change is licensed under the
[Apache License 2.0](LICENSE), like the rest of the app.

## Try the app without the real hub

`dev/mock_hub.py` is a small stand-in hub (Python 3.9+, nothing to install). It hands out practice jobs: a link
check to example.com and, if you have the test model, a short chat through your own Ollama. Point the app at it
with its own settings folder, so your real setup is never touched.

```sh
python dev/mock_hub.py                     # terminal 1; add --tier 0 for a computer without a GPU
```

macOS and Linux, terminal 2:

```sh
export SQUEEZE_CONFIG_DIR="$PWD/tmp/config" SQUEEZE_DATA_DIR="$PWD/tmp/data" SQUEEZE_NO_INSTALL=1
cargo run -- setup --hub http://127.0.0.1:8787 --code SQZ-TEST
cargo run -- run                           # or `cargo run` for the window
```

Windows (PowerShell), terminal 2:

```powershell
$env:SQUEEZE_CONFIG_DIR = "$PWD\tmp\config"; $env:SQUEEZE_DATA_DIR = "$PWD\tmp\data"; $env:SQUEEZE_NO_INSTALL = "1"
cargo run -- setup --hub http://127.0.0.1:8787 --code SQZ-TEST
cargo run -- run
```

`setup` asks Ollama for the practice model (`qwen3:0.6b`, about 0.5 GB; pick another with `--model`). The
mock hub prints each job it hands out and each result it gets back. Picture and upscale jobs, and Ask answers,
aren't mocked.

To look at the window's page in a browser without building anything, open
`ui/index.html?state=squeezing` (it loads `ui/mock.js` in place of the app). Other views:
`&view=settings`, `&theme=light`, `&step=2`.

## Before you send it

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## Ground rules

- Keep [ON-YOUR-MACHINE.md](ON-YOUR-MACHINE.md) true. A change that adds a connection, a file, a program or a
  default must update it in the same pull request.
- The app never listens for connections, never runs code it's sent, and only passes the hub's chat requests to
  Ollama through the allow-list in `safe_chat_request`. Changes that loosen this need a very good reason.
- New downloads must be pinned by SHA-256, like the ones in `src/runner.rs`.
- Words and look follow [DESIGN.md](DESIGN.md): plain, friendly copy, and the orange-on-grey palette.
- Security problems go through [SECURITY.md](SECURITY.md), not public issues.
