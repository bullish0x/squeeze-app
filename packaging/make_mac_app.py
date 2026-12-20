"""Builds The Squeeze.app for macOS (universal) and zips it with the right file modes.

The .app opens The Squeeze's own window (the same page as on Windows and Linux). It is ad-hoc signed
(no Apple Developer ID): Apple Silicon refuses to run a bundle whose code and Info.plist aren't sealed.

Usage, in three steps:
  python packaging/make_mac_app.py bundle <universal squeeze binary> <dir>   # writes <dir>/The Squeeze.app
  rcodesign sign "<dir>/The Squeeze.app"                                     # ad-hoc seal (no key)
  python packaging/make_mac_app.py zip <dir> <out.zip>

On a Mac, packaging/build_mac.sh does all of it natively (cargo, lipo, codesign, ditto).
Members install with: curl -fsSL https://gpu.tanggang.life/install.sh | sh
"""
import os, re, sys, zipfile, io, time, shutil, subprocess, tempfile
from pathlib import Path

# The version lives only in Cargo.toml; the bundle copies it.
VERSION = re.search(r'^version = "([^"]+)"', (Path(__file__).parent.parent / "Cargo.toml").read_text(), re.M).group(1)

root = "The Squeeze.app/Contents/"
plist = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>The Squeeze</string>
  <key>CFBundleDisplayName</key><string>The Squeeze</string>
  <key>CFBundleIdentifier</key><string>life.tanggang.squeeze</string>
  <key>CFBundleVersion</key><string>{version}</string>
  <key>CFBundleShortVersionString</key><string>{version}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>TheSqueeze</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHumanReadableCopyright</key><string>The Squeeze, a Tang Gang project</string>
</dict></plist>
"""
icon_png = Path(__file__).parent.parent / "assets" / "icon-1024.png"

def make_icns() -> bytes:
    # On a Mac, Apple's own sips + iconutil (no Pillow needed); elsewhere, Pillow.
    if sys.platform == "darwin" and shutil.which("iconutil"):
        with tempfile.TemporaryDirectory() as t:
            iconset = Path(t) / "icon.iconset"
            iconset.mkdir()
            for size in (16, 32, 128, 256, 512):
                for scale in (1, 2):
                    name = f"icon_{size}x{size}{'@2x' if scale == 2 else ''}.png"
                    px = str(size * scale)
                    subprocess.run(["sips", "-z", px, px, str(icon_png), "--out", str(iconset / name)], check=True, capture_output=True)
            subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(Path(t) / "icon.icns")], check=True)
            return (Path(t) / "icon.icns").read_bytes()
    from PIL import Image
    out = io.BytesIO()
    Image.open(icon_png).save(out, format="ICNS")
    return out.getvalue()
readme = """How to open The Squeeze on a Mac

The free install is the Terminal line on gpu.tanggang.life:

   curl -fsSL https://gpu.tanggang.life/install.sh | sh

That puts The Squeeze in ~/.squeeze and starts it. A browser zip is blocked by
Gatekeeper because the app is not signed by Apple. Do not pay for that.

If you already have this zip:
1. Double-click the zip if it didn't unpack itself, then drag "The Squeeze" into Applications.
2. Double-click The Squeeze. macOS will say it can't check the app for malware, because the app
   isn't signed by Apple. Click Done (not Move to Trash).
3. Open System Settings, then Privacy & Security. Scroll down and click "Open Anyway" next to
   The Squeeze, then confirm with your password or Touch ID.
4. The Squeeze opens its window. Paste your join code from gpu.tanggang.life and press Join;
   it sets up the rest. Nothing runs until you press Start.

Still won't open? Open Terminal and run this, then try again:
   xattr -cr "/Applications/The Squeeze.app"

Close the window (or press Cmd+Q) to stop squeezing. Help: https://gpu.tanggang.life/#help
"""
def bundle(binary: Path, dest: Path):
    c = dest / root
    for sub, name, data, mode in [("", "Info.plist", plist.replace("{version}", VERSION).encode(), 0o644), ("MacOS", "TheSqueeze", binary.read_bytes(), 0o755),
                                  ("Resources", "icon.icns", make_icns(), 0o644)]:
        (c / sub).mkdir(parents=True, exist_ok=True)
        (c / sub / name).write_bytes(data)
        (c / sub / name).chmod(mode)  # on a Mac this is the mode the .app keeps; the zip step sets it again by path
    (dest / "How to open.txt").write_text(readme, encoding="utf-8")

def make_zip(src: Path, out: Path):
    # Windows has no exec bit, so set modes by path: the binary is 0755, everything else 0644.
    # create_system must be 3 (Unix): on Windows Python writes 0 (MS-DOS), and macOS's unzip
    # (Archive Utility, Safari, ditto, unzip) then ignores the modes and drops the binary's exec
    # bit, so Finder says "The Squeeze.app can't be opened".
    stamp = time.localtime()[:6]
    def entry(name, mode):
        info = zipfile.ZipInfo(name, stamp)
        info.create_system = 3
        info.external_attr = mode << 16
        return info
    with zipfile.ZipFile(out, "w") as z:
        for path in sorted(src.rglob("*")):
            name = path.relative_to(src).as_posix()
            if path.is_dir():
                info = entry(name + "/", 0o40755)
                info.external_attr |= 0x10  # MS-DOS directory flag
                z.writestr(info, b"")
                continue
            mode = 0o755 if name.endswith("Contents/MacOS/TheSqueeze") else 0o644
            info = entry(name, mode | 0o100000)
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, path.read_bytes())
    print(out, out.stat().st_size)

if sys.argv[1] == "bundle":
    bundle(Path(sys.argv[2]), Path(sys.argv[3]))
elif sys.argv[1] == "zip":
    make_zip(Path(sys.argv[2]), Path(sys.argv[3]))
else:
    sys.exit(__doc__)
