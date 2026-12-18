# The Squeeze app

The Squeeze is the Tang Gang's pool of spare GPUs and CPUs. Members run this app to share their computer's spare
time to community projects, called jugs. The first jug is the [Tang Gang Life Archive](https://tanggang.life):
reading archived posts and pictures, and checking that old links still work. Each finished job is an orange, and
oranges count on the weekly leaderboard at [gpu.tanggang.life](https://gpu.tanggang.life).

This repository is the app only: one Rust program, `squeeze`, with a small web page for its window. The hub it
talks to runs separately and isn't part of this repository.

- **[What it does on your computer](ON-YOUR-MACHINE.md)**: every connection, file and program, what's on by
  default, and how to uninstall.
- **[Reporting a security problem](SECURITY.md)**
- **[Contributing](CONTRIBUTING.md)**, including how to try the app without the real hub.
- **[Code of conduct](CODE_OF_CONDUCT.md)**

## Install

Join at [gpu.tanggang.life](https://gpu.tanggang.life) to get a join code, then download the app there or from
[Releases](../../releases). It runs on Windows 10 and 11, macOS 11 and later (Apple Silicon and Intel), and
Linux (x64 and arm64, including a Raspberry Pi; the `-cli` builds need no screen).

The app uses [Ollama](https://ollama.com) to run AI models, and offers to install it if it's missing.

The builds aren't signed with a paid certificate, so the first time you open the app Windows shows "Windows
protected your PC" (choose More info, then Run anyway) and macOS asks you to allow it under System Settings →
Privacy & Security.

## Check that a download is genuine

Every download on the [Releases](../../releases) page was built by GitHub Actions from the code in this
repository, by [`release.yml`](.github/workflows/release.yml).

1. **Compare the checksum** with the release's `SHA256SUMS`:
   - Windows (PowerShell): `Get-FileHash .\squeeze-windows.exe -Algorithm SHA256`
   - macOS: `shasum -a 256 squeeze-mac.zip`
   - Linux: `sha256sum squeeze-linux-x64`
2. **Check where it was built**, with the [GitHub CLI](https://cli.github.com):

   ```sh
   gh attestation verify squeeze-windows.exe --repo bullish0x/squeeze-app
   ```

   This confirms the file was built by this repository's release workflow and names the exact commit.

The download on gpu.tanggang.life is the same file, so its checksum matches the release's.

## Build it yourself

You need [Rust](https://rustup.rs); `rust-toolchain.toml` picks the exact version.

```sh
cargo build --release --locked                          # the app with its window
cargo build --release --locked --no-default-features    # terminal only (Linux servers, no GTK needed)
```

On Linux the window needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev libgtk-3-dev` on Debian and Ubuntu).
`packaging/` has the scripts that make the release builds: `build_mac.sh` for the universal Mac app and
`build_linux.sh` for Linux builds that also run on older systems.

## Terminal use

`squeeze` with no arguments opens the window. Without a screen, or with a command, it stays in the terminal:

```sh
squeeze setup --code SQZ-XXXX    # join this computer
squeeze run                      # squeeze until you stop it
squeeze status | pause | resume
squeeze add images | remove images
```

## License

[Apache License 2.0](LICENSE).
