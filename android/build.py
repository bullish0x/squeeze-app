"""Build an isolated Android APK with platform SDK tools and a local debug key."""
import argparse
import base64
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

root = Path(__file__).resolve().parent
parser = argparse.ArgumentParser()
parser.add_argument("--test", action="store_true", help="Isolate identity and restrict traffic to the private test Hub")
args = parser.parse_args()
package = "life.tanggang.squeeze.privateapp"
sdk = Path(os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT") or Path.home()/"AppData/Local/Android/Sdk")
tools = sdk/"build-tools/36.0.0"
jar = sdk/"platforms/android-36.1/android.jar"
jdk = Path(os.getenv("JAVA_HOME") or "C:/Program Files/Android/Android Studio1/jbr")/"bin"
key = Path.home()/".android/debug.keystore"
test = args.test
output = root.parent/"target"/("squeeze-android-test.apk" if test else "squeeze-android-private.apk")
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
    script = (source/"mobile.js").read_text(encoding="utf-8-sig")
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
    if test:
        manifest = manifest.replace('android:label="The Squeeze"','android:label="Squeeze Test" android:networkSecurityConfig="@xml/test_network"')
        (res/"xml").mkdir()
        (res/"xml/test_network.xml").write_text(
            '<network-security-config><base-config cleartextTrafficPermitted="false"/>'
            '<domain-config cleartextTrafficPermitted="true"><domain>127.0.0.1</domain>'
            '</domain-config></network-security-config>',encoding="utf8")
    (build/"AndroidManifest.xml").write_text(manifest,encoding="utf8")
    base = "http://127.0.0.1:18791" if test else "https://gpu.tanggang.life"
    (build/"Build.java").write_text('package '+package+'; final class Build { static final String BASE="'+base+'"; static final boolean TEST='+str(test).lower()+'; }',encoding="utf8")
    run(tools/"aapt2","compile","--dir",res,"-o",build/"res.zip")
    run(tools/"aapt2","link","-I",jar,"--manifest",build/"AndroidManifest.xml",
        "--rename-manifest-package",package+(".test" if test else ""),"--custom-package",package,
        "-A",assets,"--java",build,"-o",build/"unsigned.apk",build/"res.zip")
    run(jdk/"javac","-encoding","UTF-8","--release","11","-cp",jar,"-d",classes,
        *sorted((root/"src").glob("*.java")),*build.rglob("*.java"))
    run(jdk/"java","-cp",tools/"lib/d8.jar","com.android.tools.r8.D8","--lib",jar,"--min-api","29",
        "--output",build,*classes.rglob("*.class"))
    with zipfile.ZipFile(build/"unsigned.apk","a") as z:
        z.write(build/"classes.dex","classes.dex")
    run(tools/"zipalign","-f","4",build/"unsigned.apk",build/"aligned.apk")
    if not key.exists():
        key.parent.mkdir(exist_ok=True)
        run(jdk/"keytool","-genkeypair","-alias","androiddebugkey","-storepass","android",
            "-keypass","android","-keystore",key,"-keyalg","RSA","-keysize","2048",
            "-validity","3650","-dname","CN=Android Debug,O=Android,C=US")
    signer = [jdk/"java","-jar",tools/"lib/apksigner.jar"]
    run(*signer,"sign","--ks",key,"--ks-pass","pass:android","--out",output,build/"aligned.apk")
    run(*signer,"verify",output)
    print(output)
