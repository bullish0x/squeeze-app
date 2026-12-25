#!/usr/bin/env python3
"""Refuse a release that is missing a platform or carries an older version. Python 3.9+, standard library only.

    python packaging/check_release.py DIR VERSION          # every file, its version, its checksum
    python packaging/check_release.py DIR VERSION --site   # and gpu.tanggang.life serves the same files

DIR holds the release's files as downloaded from GitHub. Reading the Android file needs the Android SDK build tools
(ANDROID_HOME) and Java. Exits 1 and lists every problem.
"""
import argparse
import hashlib
import io
import os
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

DESKTOP = ["squeeze-windows.exe", "squeeze-mac", "squeeze-linux-x64", "squeeze-linux-arm64",
           "squeeze-linux-x64-cli", "squeeze-linux-arm64-cli"]
ANDROID = "squeeze-android.apk"
FILES = DESKTOP + ["squeeze-mac.zip", ANDROID]
PACKAGE = "life.tanggang.squeeze"
SIGNER = "7aeaa41355b6d811a95da8056f7ea85c61d8de798b0ca9e53cd3d27971106753"
SITE = "https://gpu.tanggang.life/checksums.txt"


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def binary_version(data):
    """Every desktop build carries its own version in the name it sends to the hub."""
    found = {v.decode() for v in re.findall(rb"TheSqueeze/(\d+\.\d+\.\d+)", data)}
    return found.pop() if len(found) == 1 else None


def version_code(version):
    major, minor, patch = map(int, version.split("."))
    return major * 1_000_000 + minor * 1_000 + patch


def build_tools():
    sdk = Path(os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT") or "")
    found = [d for d in (sdk / "build-tools").glob("*") if (d / "lib/apksigner.jar").is_file()]
    if not found:
        raise RuntimeError("Set ANDROID_HOME to an Android SDK with build tools")
    return max(found, key=lambda d: [int(n) for n in re.findall(r"\d+", d.name)])


def read_apk(path):
    """(package, version name, version code, debuggable, [signer fingerprints]) from the file itself."""
    tools = build_tools()
    aapt2 = shutil.which("aapt2", path=str(tools))
    java = Path(os.environ["JAVA_HOME"], "bin", "java") if os.environ.get("JAVA_HOME") else "java"
    info = subprocess.run([aapt2, "dump", "badging", str(path)], check=True, capture_output=True, text=True, encoding="utf-8").stdout
    name, code, version = re.match(r"package: name='([^']*)' versionCode='([^']*)' versionName='([^']*)'", info).groups()
    signed = subprocess.run([str(java), "-jar", str(tools / "lib/apksigner.jar"), "verify", "--print-certs", str(path)],
                            capture_output=True, text=True, encoding="utf-8")
    signers = re.findall(r"certificate SHA-256 digest: ([0-9a-f]{64})", signed.stdout) if signed.returncode == 0 else []
    return name, version, int(code or 0), "application-debuggable" in info, signers


def problems(folder, version, apk=read_apk):
    out = []
    here = {p.name for p in folder.iterdir()}
    for name in FILES + ["SHA256SUMS"]:
        if name not in here:
            out.append(f"{name} is missing")
    for name in sorted(here - set(FILES) - {"SHA256SUMS"}):
        out.append(f"{name} doesn't belong in a release")

    for name in DESKTOP:
        if name in here:
            got = binary_version((folder / name).read_bytes())
            if got != version:
                out.append(f"{name} is {got or 'an unknown version'}, not {version}")
    if "squeeze-mac.zip" in here:
        with zipfile.ZipFile(io.BytesIO((folder / "squeeze-mac.zip").read_bytes())) as z:
            got = {v for v in (binary_version(z.read(n)) for n in z.namelist()) if v}
        if got != {version}:
            out.append(f"squeeze-mac.zip holds {', '.join(sorted(got)) or 'no known version'}, not {version}")
    if ANDROID in here:
        try:
            name, got, code, debug, signers = apk(folder / ANDROID)
        except Exception as e:
            out.append(f"{ANDROID} can't be read: {e}")
        else:
            if got != version:
                out.append(f"{ANDROID} is {got}, not {version}. Build and sign it again, even when its code hasn't changed")
            elif code != version_code(version):
                out.append(f"{ANDROID} has version code {code}, not {version_code(version)}, so phones could refuse the update")
            if name != PACKAGE:
                out.append(f"{ANDROID} is the package {name}, not {PACKAGE}")
            if debug:
                out.append(f"{ANDROID} is a debug build")
            if signers != [SIGNER]:
                out.append(f"{ANDROID} isn't signed with the project's release key, so it can't update the installed app")

    if "SHA256SUMS" in here:
        listed = {}
        for line in (folder / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
            digest, _, name = line.partition(" ")
            listed[name.strip().lstrip("*")] = digest
        for name in FILES:
            if name in here and listed.get(name) != sha256(folder / name):
                out.append(f"SHA256SUMS is wrong for {name}")
        for name in sorted(set(listed) - set(FILES)):
            out.append(f"SHA256SUMS lists {name}, which isn't in the release")
    return out


def site_problems(folder, text):
    served = {p[1]: p[0] for p in (line.split() for line in text.splitlines() if not line.startswith("#")) if len(p) >= 2}
    return [f"gpu.tanggang.life serves {'another' if name in served else 'no'} {name}"
            for name in DESKTOP + [ANDROID] if (folder / name).is_file() and served.get(name) != sha256(folder / name)]


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("folder", type=Path)
    ap.add_argument("version")
    ap.add_argument("--site", action="store_true", help="also compare with the files the website serves")
    opts = ap.parse_args()
    version = opts.version.removeprefix("v") if hasattr(str, "removeprefix") else opts.version.lstrip("v")
    if not re.fullmatch(r"\d{1,3}\.\d{1,3}\.\d{1,3}", version):
        sys.exit("The version must look like 0.9.3")
    found = problems(opts.folder, version)
    if opts.site:
        request = urllib.request.Request(SITE, headers={"User-Agent": "TheSqueezeReleaseCheck/1.0"})
        with urllib.request.urlopen(request, timeout=60) as r:
            found += site_problems(opts.folder, r.read().decode())
    for p in found:
        print(("::error::" if os.environ.get("GITHUB_ACTIONS") else "NOT READY: ") + p)
    if found:
        sys.exit(1)
    print(f"All {len(FILES)} files are here, all are {version}, and the checksums match.")


if __name__ == "__main__":
    main()
