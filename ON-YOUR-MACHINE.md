# What the Squeeze does on your computer

Everything the app reaches, writes and starts, so you can check it before you install it. If the code ever does
something this page doesn't list, that's a bug: please [report it](SECURITY.md).

Nothing runs until you press **Start**. Closing the window stops squeezing, including any picture job in progress.
(Ollama, if the app started it, keeps running like it does after you open it yourself.)

## What it connects to

The app only makes outgoing connections. It never listens for incoming ones, so nothing on the internet or your
network can connect to it.

| Where | When | Why |
|---|---|---|
| The hub, `https://gpu.tanggang.life` | While the app is open | Join, check in, fetch work and hand in results. If GitHub can't be reached, it is also asked for the newest app version (see the next row) |
| `api.github.com` | About once a day while the window is open or the terminal is squeezing | Reads the newest release of this app (`bullish0x/squeeze-app`), the official source of every version. If GitHub can't be reached it asks the hub's `/v1/app` instead. When a newer version exists, the window shows a banner and the terminal prints a line, both pointing at that GitHub release. Nothing is downloaded or installed for you |
| Ollama on this computer (`127.0.0.1:11434`, or the address in Settings or `OLLAMA_HOST`) | While squeezing | Lists and downloads the models, and runs the AI jobs when the app's own copy can't |
| A second Ollama of the app's own (`127.0.0.1`, on a free port) | While squeezing, unless you typed an Ollama address in Settings or told the app not to start Ollama | Runs the AI jobs without keeping old prompts in memory, and two side by side when the hub allows it. It only listens on this computer |
| `ollama.com` | Only if Ollama is missing and you agree to install it | Downloads Ollama's official installer (Windows and macOS). On Linux, Ollama's own script downloads its files |
| `api.github.com` and `github.com/ollama/ollama` | Linux only, if Ollama is missing and you agree to install it | Finds Ollama's newest release and downloads its `install.sh` and `sha256sum.txt` |
| `github.com` and `huggingface.co` | Only if you switch on Pictures or Upscaling | Downloads the pinned image programs and models |
| Public `https://` websites | Link-check jobs (any computer, including CPU-only) | One `HEAD` request to see whether an archived link still works |

The optional CPU image-text runner for Windows x64, Linux x64/ARM64, and macOS 15+ (Intel/Apple silicon) reads a JPEG from the existing hub media connection and sends the
recognized text to the existing result endpoint. An owner-installed pinned helper reads and writes via pipes.
The app passes no credentials or environment, writes no OCR input or output files, and never installs Python,
dependencies or models. The optional operator setup is described in [CPU OCR](CPU-OCR.md).

Spotting duplicate posts compares sets of random numbers in memory. Each number stands for three words in a row in a public post, and the text itself is not sent. The app returns which sets overlap and by how much, to the usual hub result endpoint. It needs no Ollama, additional network requests, downloads, or storage.

**The hub.** The app talks to these hub addresses, all over HTTPS with your key:

- `POST /v1/register` once, when you join with a code
- `GET /v1/me`, `POST /v1/me/name` for your stats and your optional leaderboard name. The app checks updated review totals while a submitted job is pending
- `GET /v1/needs` for the models your tier uses. The app asks your Ollama for its version when the list has a yes/no model, which needs Ollama 0.40.9 or later
- `POST /v1/jobs/next`, then `GET /v1/jobs/{id}/input`, `GET /v1/media/{id}`, `POST /v1/jobs/{id}/heartbeat` and `POST /v1/jobs/{id}/result` to do a job. A finished picture goes back with `PUT /v1/jobs/{id}/file`
- `GET /v1/runner/catalog` for the list of pinned picture models
- `POST /v1/recovery/issue` when you create a recovery code, and `POST /v1/recovery/restore` when you use one on a new computer
- `GET /v1/app` for the newest version, only when GitHub can't be reached
- One WebSocket, `wss://…/v1/lane`, for "Ask the archive" questions while you squeeze

What it sends about your computer: the graphics card's name, memory and type (CUDA, ROCm, Metal, Vulkan or
none), the processor's thread count, the amount of memory, the operating system, and the names of the Ollama
models you have. It never sends your files,
your username, your IP address on purpose (the hub sees it, like any website does), or what's on your screen.

**Link checks.** Before a link check, the app looks up the website's address and refuses it unless every address
is public. It never checks your own computer, your home network, link-local addresses, or Tailscale and other
carrier-grade NAT addresses (100.64.0.0/10). It doesn't follow redirects and sends only a `HEAD` request.

## What it does with AI jobs

- **Archive work and Ask answers** go to your own Ollama as a plain chat with a model already on this computer.
  The app builds that request from an allow-list, so the hub can't ask Ollama for anything else, such as tools,
  other models or settings. The job's text, pictures and the answer stay in memory and are never shown or saved.
- **Yes/no questions about a post** go to a small decision model in the same Ollama. The app sends only the post, the
  chat lines around it and the questions, and returns only the scores. The hub decides when this work is open.
- **When you press Start**, the app asks Ollama to download the models the hub lists for your graphics card
  (about 6.6 GB on most cards, once). If the hub switches the yes/no work on, cards with 8 GB or more fetch
  another 5.8 GB.
- **Pictures and upscaling** (off until you switch them on) run two open-source programs, pinned by SHA-256 in
  [`src/runner.rs`](src/runner.rs): [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp)
  (`sd-cli`) and [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN) (`realesrgan-ncnn-vulkan`). Each file is
  checked against its pin before it runs, and model files must come from Hugging Face or GitHub. A job's input
  and result pass through a temporary folder and are deleted when the job ends.

## What it writes

| Folder | Windows | macOS | Linux |
|---|---|---|---|
| Settings | `%APPDATA%\TangGangSqueeze` | `~/Library/Application Support/TangGangSqueeze` | `~/.config/TangGangSqueeze` |
| Downloads for Pictures and Upscaling | `%LOCALAPPDATA%\TangGangSqueeze` | `~/Library/Application Support/TangGangSqueeze/work` | `~/.local/share/TangGangSqueeze` |

- **Settings folder:** `config.json` (hub address, your key, name, limits and switches; written in one step and, on Mac and Linux, readable only by you), `recent-completions.json` (completion timestamps for the rolling hourly limit), `activity.json` (when
  work ran, kept 7 days by default, never sent anywhere), `guide-seen`, `window.lock` (macOS and Linux), `restore.pending` (a new key, kept only until a restore finishes),
  `config.old.json` (your old settings, set aside when a key stops working and you choose Join again) and
  `webview/` (the window's own browser data).
- **Downloads folder:** `runners/`, `models/`, `downloads/` and `catalog.json`. Empty unless you switch on
  Pictures or Upscaling.
- **Temporary folder:** one `squeeze-j…` folder per picture job, deleted when the job ends (and swept on the next
  start). While installing Ollama, its installer is downloaded there and deleted afterwards.
  A `squeeze-notice` folder holds the browser data of the small "already running" window, if you ever see it.
- **Windows:** the first time it opens, the app copies itself to `%LOCALAPPDATA%\Programs\TangGangSqueeze` and
  adds "The Squeeze" to the Start menu and the desktop. A later download updates that same copy when you run it.
- **macOS:** the Terminal install puts the app in `~/.squeeze`. On first open it can write
  `~/Applications/The Squeeze.app`, signed on your own computer (ad-hoc). There is no paid Apple notarization.
- **Linux:** it adds `~/.local/share/applications/life.tanggang.squeeze.desktop` and its icon to your app menu.
  The Terminal install also keeps a copy in `~/.squeeze`.
- **Ollama** keeps the models it downloads in its own folder, as it does for any other app.

`SQUEEZE_CONFIG_DIR` and `SQUEEZE_DATA_DIR` move the two folders; `SQUEEZE_NO_INSTALL=1` skips the Start menu or
app menu step. `SQUEEZE_HUB` can point a local test window at a mock hub on this computer; the live hub stays
`https://gpu.tanggang.life` unless that value is an allowed hub.

## What it starts

- **Ollama**, if it isn't running and "Start Ollama if it isn't running" is on. If Ollama is missing, the app
  asks first, then runs Ollama's official installer, only after Windows confirms it is signed by Ollama or
  macOS confirms Apple's notarization. On Linux the window downloads Ollama's GitHub `install.sh`, checks it
  against that release's `sha256sum.txt`, then asks for your password. The script still fetches Ollama's
  own bundles the way Ollama's installer does.
- **A second copy of Ollama** for archive jobs. An Ollama that is already running can't be told to drop old prompts or
  to run two jobs at once, so the app runs `ollama serve` for itself with `LLAMA_ARG_CACHE_RAM=0` and
  `OLLAMA_NUM_PARALLEL` set to one or two jobs, whichever the hub allows. On a Mac with less than 32 GB it also sets
  `OLLAMA_MAX_LOADED_MODELS=1`. It uses the same model folder and downloads nothing, and it ends when you stop, pause or
  close the app. It never starts if you typed an Ollama address in Settings or turned off "Start Ollama if it isn't
  running", and an hourly job limit keeps it at one job. If two jobs no longer fit on the card, the app goes back to one.
  If one doesn't fit either, jobs go to your usual Ollama, and the app unloads the archive's models there every 25 jobs.
- **Small system tools** that read your hardware and whether you're busy: `nvidia-smi`, `rocm-smi`, PowerShell
  (Windows), `sysctl`, `ioreg`, `pmset` and `date` (macOS), `loginctl`, `xprintidle`, `xprop`, `df` and `date` (Linux).
  NVIDIA GPU utilization and VRAM use shown in the window are sampled locally with `nvidia-smi`. The window also keeps up to 31 successful job timings per type in memory during the current session. The timing summary is never written to disk or sent to the hub.
  If idle time cannot be measured, The Squeeze waits instead of treating the computer as idle.
- **`sd-cli` and `realesrgan-ncnn-vulkan`**, only for picture jobs you switched on, at low priority, one job at a time.
- **Helpers that come with your system.** On Mac and Linux, `/bin/sh` starts the second Ollama and ends it with the app,
  and `kill` stops it. Windows uses `taskkill` to stop a picture job. On a Mac, `ditto` and `spctl` unpack and check
  Ollama, and `codesign` signs the small app bundle on your own computer. On Linux, `pkexec` asks for your password
  before Ollama's installer runs.
- **Your web browser**, when you click a link in the window.

## What's on by default, and how to turn it off

| Setting | Default | Where to change it |
|---|---|---|
| Archive work | **On** | Settings → What I squeeze → Archive |
| CPU image text (Windows x64, Linux x64/ARM64, macOS 15+ Intel/Apple silicon) | Off | `squeeze rapid-ocr on ABSOLUTE_PYTHON SHA256 ABSOLUTE_SCRIPT SHA256`, with the operator-installed helper and CPU or Both mode. |
| Spot duplicate posts | Off | Settings → What I squeeze or `squeeze archive-matching on`. Uses CPU/Both mode when Archive is enabled. |
| Answer Ask questions (Mid GPU and up) | **On** | Settings → Answer Ask questions |
| Start Ollama if it isn't running | **On** | Settings |
| Pause on battery, pause for games | **On** | Settings |
| Pictures, Upscaling | Off | Settings → What I squeeze |
| Start when this computer is idle | Off | Settings. After you press Start, sharing waits for idle time. |
| Wake when archive work arrives | Off | Settings. Uses the existing outbound hub socket while the app is sharing. |

Without the window (servers), edit `config.json`: `"answer_ask": false`, `"squeeze_archive": false`. Run
`squeeze pause` to stop taking work.

## Uninstall

1. Close the window.
2. Delete the app: on Windows, `%LOCALAPPDATA%\Programs\TangGangSqueeze` and the two "The Squeeze" shortcuts;
   on macOS, `~/.squeeze` and `~/Applications/The Squeeze.app`; on Linux, `~/.squeeze`, the `squeeze` file and the `.desktop` entry above.
3. Delete the settings and downloads folders listed under [What it writes](#what-it-writes).
4. Ollama is a separate app. Uninstall it the usual way if you don't use it for anything else, or remove just
   the models with `ollama rm <model>`.
