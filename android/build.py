"""Build private, isolated test or signed public APKs using the Android SDK."""
import argparse
import base64
import getpass
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

root = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
variant = parser.add_mutually_exclusive_group()
variant.add_argument("--test", action="store_true", help="Isolate identity and restrict traffic to the private test Hub")
variant.add_argument("--release", action="store_true", help="Sign the public Android distribution")
args = parser.parse_args()
package = "life.tanggang.squeeze.privateapp"
sdk = Path(os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT") or Path.home()/"AppData/Local/Android/Sdk")
tools = sdk/"build-tools/36.0.0"
jar = sdk/"platforms/android-36.1/android.jar"
jdk = Path(os.getenv("JAVA_HOME") or "C:/Program Files/Android/Android Studio1/jbr")/"bin"
release = args.release
if release:
    # Asked for here when not set, so neither lands in the shell history. The password isn't shown.
    key = Path(os.environ.get("SQUEEZE_SIGN_STORE") or input("Release key file (drag it here): ").strip().strip("&").strip().strip("'\""))
    if not key.is_file():
        raise SystemExit("There is no key file at that path")
    if not os.environ.get("SQUEEZE_SIGN_PASS"):
        os.environ["SQUEEZE_SIGN_PASS"] = getpass.getpass("Key password (hidden): ")
else:
    key = Path.home()/".android/debug.keystore"
test = args.test
application = "life.tanggang.squeeze" if release else package+(".test" if test else "")
output = root.parent/"target"/("squeeze-android.apk" if release else "squeeze-android-test.apk" if test else "squeeze-android-private.apk")
output.parent.mkdir(exist_ok=True)
def run(*args):
    subprocess.run([str(a) for a in args],check=True)

with tempfile.TemporaryDirectory() as tmp:
    build = Path(tmp)
    res = build/"res"
    assets = build/"assets"
    classes = build/"classes"
    classes.mkdir()
    (res/"drawable-nodpi").mkdir(parents=True)
    shutil.copytree(root/"res"/"drawable",res/"drawable")
    assets.mkdir()
    source = root/"assets"
    shutil.copy(source/"worker.js",assets/"worker.js")
    media = root.parent/"assets"
    shutil.copy(media/"icon-512.png",res/"drawable-nodpi/icon.png")
    # Only the shipped script can execute. This WebView has no network access.
    page = (source/"mobile.html").read_text(encoding="utf-8-sig")
    css = (source/"mobile.css").read_text(encoding="utf-8-sig")
    script = (root.parent/"ui"/"pairing.js").read_text(encoding="utf-8-sig") + "\n" + (source/"mobile.js").read_text(encoding="utf-8-sig")
    if "</script" in script.lower() or "</style" in css.lower():
        raise ValueError("Unsafe end tag in bundled UI source")
    for font in ("display.ttf","body.ttf","body-bold.ttf"):
        encoded = base64.b64encode((media/font).read_bytes()).decode()
        css = css.replace('url("'+font+'")', 'url("data:font/ttf;base64,'+encoded+'")')
    pin = base64.b64encode(hashlib.sha256(script.encode()).digest()).decode()
    policy = f"default-src 'none'; script-src 'sha256-{pin}'; style-src 'unsafe-inline'; font-src data:; img-src data:; base-uri 'none'; form-action 'none'"
    link = '<link rel="stylesheet" href="mobile.css">'
    deferred = '<script defer src="mobile.js"></script>'
    if link not in page or deferred not in page or '</body>' not in page:
        raise ValueError("Expected mobile.html asset links")
    page = page.replace('<head>','<head><meta http-equiv="Content-Security-Policy" content="'+policy+'">')
    page = page.replace(link,'<style>'+css+'</style>').replace(deferred,'')
    page = page.replace('</body>','<script>'+script+'</script></body>')
    (assets/"mobile.html").write_bytes(page.encode())
    manifest = (root/"AndroidManifest.xml").read_text(encoding="utf-8-sig")
    version = tomllib.loads((root.parent/"Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if release:
        major, minor, patch = map(int,version.split("."))
        if not (0 <= minor < 1000 and 0 <= patch < 1000):
            raise ValueError("Version cannot be encoded as an Android version code")
        version_code = major * 1000000 + minor * 1000 + patch
        manifest = manifest.replace('android:versionName="private"',f'android:versionName="{version}"')
        manifest = manifest.replace('android:versionCode="1"',f'android:versionCode="{version_code}"')
    if test:
        manifest = manifest.replace('android:label="The Squeeze"','android:label="Squeeze Test" android:networkSecurityConfig="@xml/test_network"')
        (res/"xml").mkdir()
        (res/"xml/test_network.xml").write_text(
            '<network-security-config><base-config cleartextTrafficPermitted="false"/>'
            '<domain-config cleartextTrafficPermitted="true"><domain>127.0.0.1</domain>'
            '</domain-config></network-security-config>',encoding="utf8")
    (build/"AndroidManifest.xml").write_text(manifest,encoding="utf8")
    base = "http://127.0.0.1:18791" if test else "https://gpu.tanggang.life"
    (build/"Build.java").write_text('package '+package+'; final class Build { static final String VERSION="'+version+'"; static final String BASE="'+base+'"; static final boolean TEST='+str(test).lower()+'; }',encoding="utf8")
    run(tools/"aapt2","compile","--dir",res,"-o",build/"res.zip")
    run(tools/"aapt2","link","-I",jar,"--manifest",build/"AndroidManifest.xml",
        "--rename-manifest-package",application,"--custom-package",package,
        "-A",assets,"--java",build,"-o",build/"unsigned.apk",build/"res.zip")
    run(jdk/"javac","-encoding","UTF-8","--release","11","-cp",jar,"-d",classes,
        *sorted((root/"src").glob("*.java")),*build.rglob("*.java"))
    run(jdk/"java","-cp",tools/"lib/d8.jar","com.android.tools.r8.D8","--lib",jar,"--min-api","29",
        "--output",build,*classes.rglob("*.class"))
    with zipfile.ZipFile(build/"unsigned.apk","a") as z:
        z.write(build/"classes.dex","classes.dex")
    run(tools/"zipalign","-f","4",build/"unsigned.apk",build/"aligned.apk")
    if not release and not key.exists():
        key.parent.mkdir(exist_ok=True)
        run(jdk/"keytool","-genkeypair","-alias","androiddebugkey","-storepass","android",
            "-keypass","android","-keystore",key,"-keyalg","RSA","-keysize","2048",
            "-validity","3650","-dname","CN=Android Debug,O=Android,C=US")
    signer = [jdk/"java","-jar",tools/"lib/apksigner.jar"]
    password = "env:SQUEEZE_SIGN_PASS" if release else "pass:android"
    signed = build/"signed.apk"
    try:
        run(*signer,"sign","--ks",key,"--ks-pass",password,"--out",signed,build/"aligned.apk")
    except subprocess.CalledProcessError:
        raise SystemExit("Not signed. Check the key file and its password, then run this again.") from None
    cert = subprocess.check_output([*signer,"verify","--print-certs",signed],text=True)
    if release:
        fingerprint = "7aeaa41355b6d811a95da8056f7ea85c61d8de798b0ca9e53cd3d27971106753"
        if "Signer #1 certificate SHA-256 digest: "+fingerprint not in cert:
            raise SystemExit("Not signed. That is another key, and phones would refuse the update. Use the key that signed 0.9.1.")
        info = subprocess.check_output([tools/"aapt2","dump","badging",signed],text=True,encoding="utf8")
        if not info.startswith(f"package: name='{application}' versionCode='{version_code}' versionName='{version}'") or "application-debuggable" in info:
            raise ValueError("Unexpected APK manifest")
    shutil.copyfile(signed,output)
    print(f"Signed The Squeeze {version} for Android: {output}" if release else output)
