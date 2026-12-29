# Changelog

One version number, kept in `Cargo.toml`. Each release is a `vX.Y.Z` tag on `main` with one GitHub release.
The release workflow copies the `## X.Y.Z` section below into that release's notes, so write it before tagging.

## Unreleased

- My Crate: link your devices so their oranges count on one leaderboard line. Open it in Settings, or run `squeeze crate` in a terminal. Each device keeps its own history, and you can unlink it at any time.
- Your Juicer ID now shows with your contribution, so you can tell your devices apart when you link them.

## 0.9.3

- Juicing no longer fills your computer's memory. Ollama used to keep up to 8 GB of old prompts for each model. Archive jobs now run on an Ollama of the app's own that keeps none, one job at a time or two, and it closes when you pause or quit. Macs with less than 32 GB also hold one model at a time.
- Model downloads work again. Newer Ollama versions refused the way the app asked for a model, so some computers stayed on "Getting ready" and never started.
- If the yes/no question model can't be downloaded, the rest of the work goes on without it.
- Opening The Squeeze while another copy is running now shows a window that says so. It used to do nothing.
- Updating while the app is open works. The new version is put in place, and closing and reopening the app finishes the update. On Windows, opening an old download no longer replaces a newer app.
- A closed app is always gone within seconds. It could stay running without a window, and then opening it again only said it was already running.
- Closing the window, or quitting with Cmd+Q, hands an unfinished job back right away. It used to stay locked for 15 minutes.
- A dropped connection no longer loses finished work or leaves the app stuck on "already busy". Results and pictures are sent again, and the Ask connection comes back by itself after sleep.
- If your key stops working, the window says so and has a Join again button. A settings file that can't be read is explained too.
- Settings are safe if the power goes out while they are being saved, and changes made in a terminal show up in the window.
- Pause for games can be switched off on Mac and Linux. Pause on battery works on more Linux laptops. Squeeze hours follow daylight saving and travel.
- "Archive fingerprints" is now called what it is: spotting duplicate posts. It is optional, uses the processor and downloads nothing.
- The main card no longer covers the one below it in a small window.
- The disk space check looks at the folder your Ollama really uses, and the app checks your hardware less often.
- Android: a dropped connection no longer ends your session or loses finished work. The app keeps the result and sends it again.
- Android: stopping hands in a finished job first. If your key stops working, the app says so and has a Join again button.
- Android: the app shows its version, tells you when a newer one is out, and says "spotting duplicate posts" like the desktop app. It no longer sends your phone's model with each request.

## 0.9.2

- Two jobs at once on graphics cards, when the hub allows it. The app runs a second Ollama of its own for this, on your computer only, and closes it when you pause or quit.
- A new kind of job: yes/no questions about unclear public posts. It is for cards with 8 GB or more and Ollama 0.40.9 or later. When the hub opens these jobs, the app downloads one more model, about 5.8 GB.
- Short jobs hand in up to a second sooner.
- The Android app has not changed. This release carries the same file as 0.9.1.

## 0.9.1

- Install The Squeeze on Android 10 or newer. Match archive excerpts with CPU or WebGPU in five-minute sessions. Optional background sessions include a countdown notification and a Stop button.
- Create a single-use recovery code in Settings before switching devices. Restore your tag, public name, points and history on a replacement computer, phone or browser.
- Restoring signs out the old installation. The replacement starts paused and uses its own hardware for future work. Save a new code after each move.
- Existing juicers can update in place. Keep your settings file. A new invite creates a separate juicer starting at zero.
- Desktop setup protects existing settings. Run `squeeze --version` to check your installed version.

## 0.9.0

- The new Blend dashboard shows the current job, session time, points and weekly rank in light and dark themes.
- Track archive progress across all five work types, including CPU image text.
- Filter the latest 20 contributions by review status and see when pending work earns points.
- Open This computer to check hardware, available work and local activity.

- Optional CPU image text supports macOS 15 and later on Intel and Apple silicon.

## 0.8.0

- Optional CPU image text now supports Windows x64 and Linux x64 as well as Linux ARM64.
- Pin the local Python interpreter, virtual environment settings, and helper script. Windows also checks the base executable and Python DLL. The app keeps its existing opt-in requirement.

## 0.7.0

- See archive progress by work type and your last 20 tracked contributions with review status and earned orange credit.
- Use `squeeze status` for progress and `squeeze history` for contributions from a terminal.
- A Linux ARM64 operator can opt into CPU image text with a locally installed, pinned RapidOCR helper.

## 0.6.0

- CPU and Both modes can opt in to matching archive fingerprints without Ollama. The app highlights matching when it waits for work.
- Submitted jobs and weighted orange credit have separate totals. Result feedback shows credit awarded immediately, pending review, or a returned job, and refreshes review totals while waiting.
- See verified archive counts and percentage, tracked impact, and earned achievements. New members can opt into matching during setup and get first-session guidance.
- The archive runner accepts bounded repetition controls for model jobs.

## 0.5.0 (2026-12-20)

- Choose Light, Balanced, Full or Custom. Apple silicon now uses the same memory allowance for the tier preview and work selection.
- Pausing takes effect before model preparation. The hourly limit survives a restart, and failed work no longer appears as a success.
- The app retries temporary delivery errors using the same job lease. Compatible installations can opt in to work notifications while standing by.
- Filter activity and check connection status, recent job timings and supported NVIDIA memory readings. Timings use actual successful jobs and stay in memory.
- Identify yourself and unnamed members on the leaderboard by install tag.
- See contribution totals for newly tracked work and check release notes from Settings.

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
  0.3.0 were handed out from gpu.tanggang.life.
- **v0.2.0 and v0.3.0 releases.** Kept here as pre-releases marked "early test build", with the files saved from
  that time and their checksums. They weren't built by GitHub Actions; v0.3.0's tag is on ac5dc1c, the code it
  was built from, and v0.2.0's is on the first commit only because GitHub needs one. Neither has an update check.
- **v0.1.0, first public release.** When the code moved here, the version was reset to 0.1.0 and released.
  Because early builds already went up to 0.3.0, that reset made the numbers run backwards.
- **0.2.0 again.** Work that was briefly numbered 0.2.0 before release; it shipped as 0.4.0.
