<div align="center">
  <img src="assets/icon-512.png" alt="The Squeeze" width="96" />
  <h1>The Squeeze</h1>
  <p><strong>Share spare GPU or CPU time with the Tang Gang pool — powered by Cloudflare &amp; Ollama.</strong></p>

  <p>
    <a href="https://github.com/bullish0x/squeeze-app/actions/workflows/ci.yml"><img src="https://github.com/bullish0x/squeeze-app/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
    <a href="https://github.com/bullish0x/squeeze-app/releases"><img src="https://img.shields.io/github/v/release/bullish0x/squeeze-app?color=ff7d1c&label=release" alt="Release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-blue" alt="Apache 2.0 License" /></a>
    <img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-222226" alt="Windows | macOS | Linux" />
    <img src="https://img.shields.io/badge/built%20with-Rust-orange" alt="Built with Rust" />
  </p>

  <p>
    <a href="#install">Install</a> ·
    <a href="#verify-downloads">Verify Downloads</a> ·
    <a href="#safety--transparency">Safety</a> ·
    <a href="#build-it-yourself">Build from Source</a> ·
    <a href="#terminal-use">CLI</a> ·
    <a href="#contributing">Contributing</a>
  </p>

  <img src="assets/screenshot-dark.png" alt="The Squeeze desktop app" width="760" />
</div>

---

The Squeeze is the Tang Gang's pool of spare GPUs and CPUs. Members run this app to share their computer's spare time with community projects, called **jugs**. The first jug is the [Tang Gang Life Archive](https://tanggang.life): reading archived posts and pictures, and checking that old links still work. Each finished job is an **orange**, and oranges count on the weekly leaderboard at [gpu.tanggang.life](https://gpu.tanggang.life).

This repository is the desktop &amp; CLI app only: one Rust binary, `squeeze`, with a lightweight web UI for its window. The hub it talks to runs separately on Cloudflare and isn't part of this repository.

## Safety & Transparency

- **No incoming connections:** The app only makes outgoing HTTPS/WSS requests—nothing listens on your network.
- **No code execution:** AI jobs run locally through your own [Ollama](https://ollama.com) using a strict allow-listed chat payload. Job inputs and outputs stay in memory and are never saved to disk.
- **Public link checks only:** Link-check jobs refuse private, loopback, link-local, and Tailscale/CGNAT addresses before making a `HEAD` request.
- **Pinned optional runners:** Picture &amp; upscaling jobs are off by default and verify every downloaded runner/model against pinned SHA-256 hashes.
- **Full audit:** See **[ON-YOUR-MACHINE.md](ON-YOUR-MACHINE.md)** for every URL, file path, and process the app touches.

## Install

1. Existing users should update in place or restore with a recovery code on a replacement device. New juicers can get a one-time join code at **[gpu.tanggang.life](https://gpu.tanggang.life)**.
2. Download the app from **[gpu.tanggang.life](https://gpu.tanggang.life)** or **[GitHub Releases](../../releases)**:

| Platform | Download | Notes |
| --- | --- | --- |
| **Windows 10 / 11** | `squeeze-windows.exe` | First run: click **More info → Run anyway** (unsigned binary). |
| **macOS 11+ (Universal)** | Terminal line on the site | `curl -fsSL https://gpu.tanggang.life/install.sh \| sh`. A browser zip is blocked by Gatekeeper. |
| **Linux (x64 / arm64)** | `squeeze-linux-*` / `-cli` | Or run `curl -fsSL https://gpu.tanggang.life/install.sh \| sh` |
| **Android 10+** | [squeeze-android.apk](https://gpu.tanggang.life/download/squeeze-android.apk) | [Phone setup and recovery](android/README.md) |

The desktop app uses [Ollama](https://ollama.com) to run AI models and offers to install it if missing. Nothing runs until you press **Start squeezing**, and closing the window stops work immediately.

## Move a juicer to a replacement computer

On a Hub with recovery enabled, new and existing juicers can open Settings → Juicer recovery → Create recovery code. Save the code privately in a password manager. Anyone with the code can take over that juicer. Generating another code replaces the previous one. Save it before losing the old installation.

On the unjoined replacement, select **Restore existing juicer** and enter the code. Your original tag, points, public name and Hub contribution history follow you. Device settings and installed models stay local. Restore signs out the previous installation and consumes the code. Review your new settings and make a fresh code. If the network drops, retry on that same replacement computer.

For a terminal, run `squeeze recovery-code --replace` privately. The code appears once on standard output. On the replacement, pipe the code from your password manager to `squeeze restore` on standard input. Never put it on the command line, in a log or in a screenshot. Add `--archive-matching` to opt into CPU matching. Use `squeeze resume` when ready.

## Verify Downloads

GitHub Actions builds desktop downloads via [release.yml](.github/workflows/release.yml). Android releases are signed separately. Find both on the [Releases](../../releases) page or [gpu.tanggang.life](https://gpu.tanggang.life).

1. **Compare the SHA-256 checksum** against the published sums once the hub lists them next to the Terminal line:
   - **Windows (PowerShell):** `Get-FileHash .\squeeze-windows.exe -Algorithm SHA256`
   - **macOS / Linux curl install:** `shasum -a 256 ~/.squeeze/squeeze` (Linux: `sha256sum ~/.squeeze/squeeze`)
   - **Linux file download:** `sha256sum squeeze-linux-x64`
2. **Verify desktop build provenance** with the [GitHub CLI](https://cli.github.com):

   ```sh
   gh attestation verify squeeze-windows.exe --repo bullish0x/squeeze-app
   ```

   This proves the binary was built by this repository's release workflow from the exact tagged commit. The curl installer itself should refuse a download that does not match the published hash; that check lives on the hub.

## Build it yourself

You need [Rust](https://rustup.rs); `rust-toolchain.toml` pins the exact toolchain version.

```sh
cargo build --release --locked                          # desktop app with window
cargo build --release --locked --no-default-features    # terminal only (Linux servers, no GTK needed)
```

On Linux, the windowed build requires WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev libgtk-3-dev` on Debian/Ubuntu). `packaging/` contains the release build scripts (`build_mac.sh` and `build_linux.sh`).

## My Crate

My Crate puts all your devices on one leaderboard line. Each device still keeps its own oranges, history and Juicer ID.

1. Join on each device first.
2. On the device whose name you want to keep, open **Settings → My Crate** and create a code. It works for five minutes.
3. On the other device, open My Crate, enter the code and check the Juicer ID it shows.
4. Approve the request on the first device.

You can unlink a device at any time, and its oranges go back to its own line. Keep codes private. To move a juicer to a new computer, use recovery instead.

In a terminal, use `squeeze crate` to see your crate, `squeeze crate issue` and `squeeze crate approve` on the first device, and `squeeze crate join` on the other. `squeeze crate cancel` withdraws a request and `squeeze crate unlink` separates a device.

## Terminal use

`squeeze` with no arguments opens the window. Without a display, or with a subcommand, it runs in the terminal:

```sh
squeeze setup --code SQZ-XXXX    # join this computer and get ready
squeeze join --code SQZ-XXXX     # same as the window's Join: register, prepare, then wait
squeeze run                      # squeeze until you stop it
squeeze status | pause | resume
squeeze crate                    # link your devices on the leaderboard
squeeze add images | remove images
```

## Contributing

- **[Contributing Guide](CONTRIBUTING.md)** — issue-first workflow and local testing with `dev/mock_hub.py` (no real hub needed)
- **[Security Policy](SECURITY.md)** — how to report a vulnerability privately
- **[Code of Conduct](CODE_OF_CONDUCT.md)**

## License

Licensed under the [Apache License 2.0](LICENSE).
