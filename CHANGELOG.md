# Changelog

One version number, kept in `Cargo.toml`. Each release is a `vX.Y.Z` tag on `main` with one GitHub release.
The release workflow copies the `## X.Y.Z` section below into that release's notes, so write it before tagging.

## 0.4.2 (2026-12-20)

- The window shows who you are on the leaderboard: your name and install tag (`@name #a1b2`), or `Juicer #a1b2`
  when you haven't picked a name. Juicers without a name are now listed on the board under that tag.
- "To pass" on the standing line names an unnamed juicer by its tag instead of a question mark.

## 0.4.1 (2026-12-20)

- Update notice everywhere: the window and the terminal both check GitHub Releases, the official source, about once
  a day (the hub's answer is the fallback). When a newer version is out, the window shows a banner and the terminal
  prints a line with the release link and how to install it.

## 0.4.0 (2026-12-20)

The first release after the numbering mix-up below. It is numbered above every build members may already have.

- Update check: about once a day the window asks the hub whether a newer app exists and points updates at
  gpu.tanggang.life.
- Mac and Linux install into `~/.squeeze` through the Terminal line; a later download updates the same copy.
- Linux: Ollama's install script is checked against its release checksums before it runs.
- `squeeze join --code ...` does the window's Join from the terminal.
- Settings are written in one step and, on Mac and Linux, readable only by you.
- Squeezing waits when idle time can't be measured, instead of assuming the computer is idle.
- Squeezing is blocked until the required models match, and the window shows an update notice and idle limits.

## Numbering before 0.4.0

- **0.1.0 to 0.3.0, early builds.** Before this repository was public, test builds numbered 0.1.0, 0.2.0 and
  0.3.0 were handed out from gpu.tanggang.life. The downloads there still report 0.3.0.
- **v0.1.0, first public release.** When the code moved here, the version was reset to 0.1.0 and released.
  Because early builds already went up to 0.3.0, that reset made the numbers run backwards.
- **v0.3.0 tag.** A tag left on a commit from just before the reset. It has no release and isn't a version
  anyone should install.
- **0.2.0.** Work that was briefly numbered 0.2.0 before release; it ships as 0.4.0.
