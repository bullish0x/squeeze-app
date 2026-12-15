#!/bin/sh
# Builds the Linux Squeeze app in a podman container on a Linux machine of the target's own CPU
# (an x86_64 box for x64, a Raspberry Pi or other arm64 box for arm64). No cross-compiling.
#
#   sh packaging/build_linux.sh window [out-dir]   # the window app: needs WebKitGTK 4.1, glibc 2.35+ (Ubuntu 22.04)
#   sh packaging/build_linux.sh cli    [out-dir]   # the terminal app: glibc 2.28+ (AlmaLinux/RHEL 8, Debian 10)
#   sh packaging/build_linux.sh test   [out-dir]   # runs both builds on those old systems; screenshots the window
#
# Writes <out-dir>/squeeze-linux-<x64|arm64> (window) and squeeze-linux-<x64|arm64>-cli (default out-dir:
# target/linux-native). Throttle with SQUEEZE_CPUS (default 2) and SQUEEZE_MEMORY (default 3g); everything in
# the container runs at nice 19, so it gives way to whatever else the machine is doing.
set -eu
cd "$(dirname "$0")/.."
kind="$1"
out="${2:-target/linux-native}"
toolchain="${SQUEEZE_TOOLCHAIN:-1.100.1}"
cpus="${SQUEEZE_CPUS:-2}"
memory="${SQUEEZE_MEMORY:-3g}"
case "$(uname -m)" in
  x86_64) arch=x64 ;;
  aarch64) arch=arm64 ;;
  *) echo "No Squeeze build for $(uname -m)"; exit 1 ;;
esac
cache="${XDG_CACHE_HOME:-$HOME/.cache}/squeeze-build"
mkdir -p "$cache" "$out"
ubuntu=docker.io/library/ubuntu:22.04
alma=docker.io/library/almalinux:8
webkit_dev="apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq curl build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev >/dev/null"
rust="[ -x /cache/cargo/bin/cargo ] || curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --no-modify-path --default-toolchain $toolchain; /cache/cargo/bin/rustup toolchain install $toolchain --profile minimal >/dev/null"

in_box() {  # in_box <image> <script>
  podman run --rm --cpus "$cpus" --memory "$memory" \
    -v "$PWD:/src:z" -v "$cache:/cache:z" -w /src \
    -e CARGO_HOME=/cache/cargo -e RUSTUP_HOME=/cache/rustup \
    "$1" nice -n 19 sh -c "$2"
}
glibc() { grep -aoE 'GLIBC_[0-9]+\.[0-9]+(\.[0-9]+)?' "$1" | sort -uV | tail -1; }

case "$kind" in
  window)
    in_box "$ubuntu" "set -e; $webkit_dev; $rust; /cache/cargo/bin/cargo +$toolchain build --release --locked --target-dir target/linux-window -j $cpus"
    cp target/linux-window/release/squeeze "$out/squeeze-linux-$arch"
    echo "$out/squeeze-linux-$arch needs $(glibc "$out/squeeze-linux-$arch")" ;;
  cli)
    in_box "$alma" "set -e; dnf -y -q install gcc >/dev/null; $rust; /cache/cargo/bin/cargo +$toolchain build --release --locked --no-default-features --target-dir target/linux-cli -j $cpus"
    cp target/linux-cli/release/squeeze "$out/squeeze-linux-$arch-cli"
    echo "$out/squeeze-linux-$arch-cli needs $(glibc "$out/squeeze-linux-$arch-cli")" ;;
  test)
    # The terminal app on the oldest systems it supports. `hardware` needs no network and no join code.
    for image in "$alma" docker.io/library/debian:10; do
      echo "== cli on $image"
      in_box "$image" "/src/$out/squeeze-linux-$arch-cli hardware"
    done
    # The window on Ubuntu 22.04 under a virtual screen: open the welcome guide, screenshot it, close it.
    echo "== window on $ubuntu"
    in_box "$ubuntu" "set -e; apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libwebkit2gtk-4.1-0 xvfb x11-apps imagemagick >/dev/null
      export HOME=/tmp/home SQUEEZE_NO_INSTALL=1 SQUEEZE_TEST_THEME=dark; mkdir -p \$HOME
      Xvfb :99 -screen 0 1280x860x24 >/dev/null 2>&1 & sleep 2; export DISPLAY=:99
      /src/$out/squeeze-linux-$arch --window > /tmp/window.log 2>&1 & app=\$!
      sleep 25; kill -0 \$app && echo 'window is up'
      import -window root /src/$out/window-$arch.png
      kill \$app; wait \$app 2>/dev/null || true; tail -5 /tmp/window.log"
    echo "screenshot: $out/window-$arch.png" ;;
  *) sed -n 2,11p "$0"; exit 1 ;;
esac
