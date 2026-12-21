# Optional CPU image text

The Squeeze can use a locally installed RapidOCR helper in CPU or Both mode on 64-bit ARM Linux. This setup was
benchmarked on a Raspberry Pi 4 with 4 GB RAM and Fedora. It stays off on new and existing installs until the
operator opts in. The normal installer does not set up Python or download models.

Use the helper and matching wheel versions from the same reviewed Squeeze source revision as your build.
The benchmark used CPython 3.12 on the Pi. Keep the environment and executable in a directory you control.

```sh
runner="$HOME/.local/share/squeeze-rapidocr"
mkdir -p "$runner"
chmod 700 "$runner"
uv venv --python /usr/bin/python3.12 "$runner/.venv"
uv pip install --python "$runner/.venv/bin/python" --only-binary :all: --no-deps -r packaging/rapidocr-requirements.txt
{ printf '#!%s -IB\n' "$runner/.venv/bin/python"; cat packaging/rapidocr.py; } > "$runner/rapidocr"
chmod 700 "$runner/rapidocr"
"$runner/rapidocr" --probe
```

The probe expects `{"ready": true}`. It checks the pinned RapidOCR, ONNX Runtime and OpenCV versions, verifies the three
bundled ONNX models, and loads the CPU runtime. It uses no jobs. The helper path and its interpreter path must be
absolute and contain no spaces. The desktop hashes the executable before advertising it and again before it accepts
an image. Clearing the helper configuration leaves the operator's files in place.

```sh
squeeze mode cpu
helper_sha=$(sha256sum "$runner/rapidocr" | cut -d ' ' -f 1)
squeeze rapid-ocr on "$runner/rapidocr" "$helper_sha"
squeeze status
```

Use `squeeze mode both` if the machine also shares GPU time. Archive work must be enabled. The next check-in advertises
the capability while sharing. `squeeze rapid-ocr off` removes the opt-in. Settings and existing jobs are unaffected.

The helper reads one bounded JPEG on standard input and writes one JSON object with a `text` field on standard output.
An empty text field is a valid read. The app passes no hub credentials or job-supplied arguments, enforces a time limit,
and sends only the recognized text back to the hub. Keep the runtime isolated and review changes to its wheel pins and
the helper's checksum before re-enabling after an update.
