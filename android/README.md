# The Squeeze on Android

For Android 10 and newer. Open [the signed APK](https://gpu.tanggang.life/download/squeeze-android.apk) and allow installation from your browser or file manager if prompted. Turn that permission off again after installation. The Android client speaks to the Hub directly. It does not require a PC, an installed model or a separate browser session.

## Try it

1. If moving devices, use Restore first. New users can open **The Squeeze** and get a fresh one-time code from the Hub. Joining creates a separate phone identity. A code already used on a computer cannot be reused.
2. Choose **Auto**, **CPU** or **GPU** and start a session. The phone spots duplicate public posts by comparing sets of numbers that stand for their words. It never gets the posts themselves. Auto uses the native CPU because it was faster for typical packets on the Pixel 6a. GPU requests WebGPU and falls back to CPU if unavailable.
3. Sessions last up to five minutes. If the connection drops, the session goes on and a finished job is kept and sent again until its lease runs out. By default, switching apps or locking the phone stops work. To continue with the screen off, enable **Background sessions** in Settings and allow notifications. Start each session yourself. The notification shows a countdown and a **Stop** action. Battery Saver, an unplugged battery at or below 20%, a battery temperature at or above 38 °C or Android's moderate thermal status and above all stop work.
4. A submitted job is pending until Archive review. Both engines use the same matching lane and CPU leaderboard. A valid result can contain zero matches. The board may take another 30 seconds to show a credit.

Both the signed APK and private HTTPS build use the **live** Hub. Private testers should generate a recovery code in the updated private app before switching to the separately signed public app. Use the isolated test build for development and score testing.

## Updates

When it opens, and at most once a day while it stays open, the app asks the Hub's public address `/v1/app` for the newest version. If there is one, a button opens gpu.tanggang.life. The app never downloads or installs an update itself. Requests carry the app's version and no phone model. The version is at the bottom of the screen.

## Move a juicer

Recovery requires a Hub with recovery enabled. On a signed-in installation, stop work and choose **Settings → Juicer recovery → Create recovery code**. Save the code away from this phone. Generating a replacement invalidates the previous code.

On an unjoined installation, choose **Restore with recovery code**. The previous installation loses access. The tag, public name, credit and history stay with the same juicer. Start a new session only after checking the new device settings. Create a fresh recovery code after the move. If the connection drops, refresh on the receiving installation and retry there with the same code.

My Crate links juicers that have already joined. It doesn’t move a login. Stop your session, then open **Settings → My Crate**. The primary device makes a five-minute code and approves the other device after you check its Juicer ID. Scan the QR code with any camera app and paste its text. The app needs no camera permission.

An invite starts a separate juicer. Never remove an existing installation’s only key without first saving a recovery code. There is no recovery by public name or tag.

## Build locally

Use Python 3.11+, a JDK with Java 11 compilation support, Android SDK platform 36.1 and Build Tools 36.0.0. Set `JAVA_HOME` and `ANDROID_HOME` to the installed tools. From the app repository root run

```sh
python android/build.py
adb install -r target/squeeze-android-private.apk
```

The APK is signed locally with the Android debug key. Keep that key outside the repository. Reinstalling with the same key preserves local preferences. The Hub membership secret is encrypted with an app-specific Android Keystore key. Removing the app or forgetting the phone removes local access.

## Release signing

The public package is `life.tanggang.squeeze`. Its signing certificate SHA-256 fingerprint is `7AEAA41355B6D811A95DA8056F7EA85C61D8DE798B0CA9E53CD3D27971106753`. Verify with `apksigner verify --print-certs squeeze-android.apk`.

Every release needs its own Android file, even when no Android code changed: phones and people both go by the version number.

1. At the release tag, run `python android/build.py --release`. It asks for the key file and its password, which stays hidden. `SQUEEZE_SIGN_STORE` and `SQUEEZE_SIGN_PASS` can supply them instead. Never upload the key.
2. Run `python android/check_ui.py --release`.
3. Add `target/squeeze-android.apk` to the draft release and put its digest in `SHA256SUMS`.
4. Put the same files on the website.
5. Run the **Publish** workflow. It refuses a release with a platform missing, an older version, a different signer, wrong checksums, or a website that serves other files.

## Isolated device testing

After building the private APK, run `python android/check_ui.py` with Python Playwright and Chromium installed. It renders the packaged interface offline with synthetic account data. The checks cover both themes, five widths, background permission state, session and review feedback, and delayed profile loading. Use a physical device for Android notification and lifecycle tests.

`python android/build.py --test` produces `target/squeeze-android-test.apk` with a separate application ID and separate storage. The test build uses only `http://127.0.0.1:18791`. Forward this device port with ADB reverse to an isolated local Hub configured with browser matching enabled. Expose only the participant endpoints. Keep sync endpoints, the Archive and test controls off the phone.

Test each engine with a known public matching packet. Confirm the lease is returned on interruption and the job can be claimed again. Check the result against the Archive matcher. Before review, points must remain unchanged. Import the receipt twice and replay the impact event. Confirm one credit in history and on the weekly board. Check battery and heat cutoffs, reset any simulated battery state, and remove the temporary port mapping.
