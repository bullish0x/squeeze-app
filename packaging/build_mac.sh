#!/bin/sh
# Builds The Squeeze.app natively on a Mac (Apple Silicon or Intel) and zips it for download.
#
#   sh packaging/build_mac.sh [out-dir]        # default out-dir: target/mac-native
#
# Writes <out-dir>/squeeze-mac (the universal binary install.sh downloads) and
# <out-dir>/squeeze-mac.zip (The Squeeze.app + How to open.txt). Members install
# with: curl -fsSL https://gpu.tanggang.life/install.sh | sh
# The app is ad-hoc signed (no Apple Developer ID), the same as the rcodesign build from Windows.
# Needs: rustup, Xcode Command Line Tools, python3. Set SQUEEZE_JOBS to limit cargo's jobs.
set -eu
cd "$(dirname "$0")/.."
out="${1:-target/mac-native}"
toolchain="${SQUEEZE_TOOLCHAIN:-1.100.1}"
jobs="${SQUEEZE_JOBS:-4}"
export MACOSX_DEPLOYMENT_TARGET=11.0   # matches LSMinimumSystemVersion in the Info.plist

rustup toolchain install "$toolchain" --profile minimal --target aarch64-apple-darwin --target x86_64-apple-darwin >/dev/null
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  nice -n 10 cargo "+$toolchain" build --release --locked --target "$t" -j "$jobs"
done

rm -rf "$out"
mkdir -p "$out/zip"
lipo -create -output "$out/squeeze-mac" target/aarch64-apple-darwin/release/squeeze target/x86_64-apple-darwin/release/squeeze
codesign --force --sign - --identifier life.tanggang.squeeze "$out/squeeze-mac"

python3 packaging/make_mac_app.py bundle "$out/squeeze-mac" "$out/zip"
app="$out/zip/The Squeeze.app"
codesign --force --deep --sign - --identifier life.tanggang.squeeze "$app"
codesign --verify --deep --strict --verbose=2 "$app"
lipo -archs "$app/Contents/MacOS/TheSqueeze"

# ditto keeps the exec bit and the signature; --norsrc leaves out AppleDouble (._) files.
(cd "$out/zip" && ditto -c -k --norsrc . ../squeeze-mac.zip)
ls -l "$out/squeeze-mac" "$out/squeeze-mac.zip"
