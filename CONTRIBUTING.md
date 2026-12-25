# Contributing

Thanks for helping squeeze. For now, the way to contribute is through **issues**: tell us what broke, or what the
app could do better. The maintainers make the code changes themselves.

**Pull requests from outside the team aren't accepted yet.** If you open one, we'll close it with thanks and ask
you to describe the change in an issue instead, so nothing good gets lost. We may open the repository to pull
requests later.

The Squeeze is run by volunteers, so replies are best effort.

## Reporting a bug or an idea

Open an [issue](../../issues/new/choose) and pick **Something isn't working** or **Idea or improvement**.

- **Never paste your join code, your key (the `token` in `config.json`), your settings file, or logs that contain
  them.** Anyone with your key can squeeze as you.
- Include the app version (Settings shows it at the bottom) and your computer, e.g. "Windows 11, RTX 3070 8 GB".
- Security problems go through [SECURITY.md](SECURITY.md), never a public issue.

Please follow the [code of conduct](CODE_OF_CONDUCT.md).

## Trying the app without the real hub

Useful for checking a bug before you report it, or for reading how the app works. `dev/mock_hub.py` is a small
stand-in hub (Python 3.9+, nothing to install). It hands out practice jobs: a link check to example.com and, if
you have the test model, a short chat through your own Ollama. Add `--decide MODEL` for yes/no questions and
`--parallel 2` for two jobs at once. Point the app at it with its own settings folder,
so your real setup is never touched.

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

`setup` asks Ollama for the practice model (`qwen3:0.6b`, about 0.5 GB; pick another with `--model`). The mock
hub prints each job it hands out and each result it gets back. Picture and upscale jobs, and Ask answers, aren't
mocked.

To look at the window's page in a browser without building anything, open `ui/index.html?state=squeezing` (it
loads `ui/mock.js` in place of the app). Other views: `&view=settings`, `&theme=light`, `&step=2`.

## Rules the maintainers' changes follow

- [ON-YOUR-MACHINE.md](ON-YOUR-MACHINE.md) stays true. A change that adds a connection, a file, a program or a
  default updates it in the same commit.
- The app never listens for connections, never runs code it's sent, and only passes the hub's chat requests to
  Ollama through the allow-list in `safe_chat_request`.
- New downloads are pinned by SHA-256, like the ones in `src/runner.rs`.
- `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings` pass; CI checks both.
