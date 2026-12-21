# Optional CPU image text

The Squeeze can run a locally installed RapidOCR helper in CPU or Both mode on Windows x64, Linux x64 or ARM64, and macOS 15 or later (Intel or Apple silicon).
Linux needs glibc 2.28 or newer for the locked wheels. A Raspberry Pi needs a 64-bit Linux install. The normal
Squeeze installer never sets up Python or opts you in.

Use CPython 3.12 and the helper and wheel list from the same reviewed Squeeze source revision as your build.
Run these commands from that source checkout. Keep your virtual environment and helper in a directory you control.

## Windows x64 (PowerShell)

```powershell
$runner = Join-Path $env:LOCALAPPDATA 'Squeeze RapidOCR'
$venv = Join-Path $runner '.venv'
New-Item -ItemType Directory -Path $runner -Force | Out-Null
uv venv --python 3.12 $venv
$python = Join-Path $venv 'Scripts\python.exe'
uv pip install --python $python --require-hashes --only-binary :all: --no-deps -r packaging/rapidocr-requirements.txt
$helper = Join-Path $runner 'rapidocr.py'
Copy-Item -LiteralPath 'packaging/rapidocr.py' -Destination $helper
$pythonSha = (Get-FileHash -LiteralPath $python -Algorithm SHA256).Hash
$helperSha = (Get-FileHash -LiteralPath $helper -Algorithm SHA256).Hash
squeeze mode cpu
squeeze rapid-ocr on "$python" "$pythonSha" "$helper" "$helperSha"
squeeze status
```

The app launches the venv's `python.exe` directly. It accepts paths with spaces, checks the launcher and script
against the supplied hashes, and records hashes for `pyvenv.cfg`, the redirected base `python.exe`, and the base
`python312.dll`. A batch file, executable alias, or Python wrapper is unnecessary.

## Linux x64 or ARM64 and macOS

```sh
runner="$HOME/.local/share/squeeze-rapidocr"
if [ "$(uname -s)" = Darwin ]; then
  runner="$HOME/Library/Application Support/Squeeze RapidOCR"
fi
mkdir -p "$runner"
chmod 700 "$runner"
uv venv --python 3.12 "$runner/.venv"
python="$runner/.venv/bin/python"
uv pip install --python "$python" --require-hashes --only-binary :all: --no-deps -r packaging/rapidocr-requirements.txt
helper="$runner/rapidocr.py"
install -m 600 packaging/rapidocr.py "$helper"
if [ "$(uname -s)" = Darwin ]; then
  python_sha=$(shasum -a 256 "$python" | cut -d ' ' -f 1)
  helper_sha=$(shasum -a 256 "$helper" | cut -d ' ' -f 1)
else
  python_sha=$(sha256sum "$python" | cut -d ' ' -f 1)
  helper_sha=$(sha256sum "$helper" | cut -d ' ' -f 1)
fi
squeeze mode cpu
squeeze rapid-ocr on "$python" "$python_sha" "$helper" "$helper_sha"
squeeze status
```

On macOS, use native CPython 3.12 for your Mac. OpenCV's locked wheels require macOS 15 or later.
The wheel lock selects ONNX Runtime 1.23.2 for Intel macOS and 1.32.0 everywhere else.
Both runtimes use the same verified RapidOCR model files.

Existing Linux ARM64 installs configured with the older executable helper continue to work. To move to the new
setup, run the steps above. The same wheel lock supplies the headless OpenCV package for its `cv2` module.

## What the app runs

Enabling the helper first probes the local runtime and verifies the three bundled ONNX models. The new setup launches
Python with `-I -B -X utf8`, ignores global user packages and Python environment settings, and rechecks the pins before
offering work and accepting an image. If you update or move the runtime, repeat the opt-in with the new hashes.

Use `squeeze mode both` if the computer also shares GPU time. Archive work must be enabled. The next check-in advertises
CPU image text while sharing. `squeeze rapid-ocr off` clears the opt-in and leaves your installed files in place.

The helper reads one bounded JPEG from standard input and returns a single JSON object with a `text` field. The app
passes no hub credentials or job-controlled arguments to Python and puts no job images or text on disk. An empty text
field is a valid read. The job uses the existing hub media fetch and result endpoint.
