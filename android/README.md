# The Squeeze on Android

Private test build for Android 10 and newer. It uses the desktop artwork and typefaces. The Android client speaks to the Hub directly. It does not require a PC, an installed model or a separate browser session.

## Try it

1. Open **The Squeeze** and get a fresh one-time code from the Hub. Joining creates a separate phone identity. A code already used on a computer cannot be reused.
2. Choose **Auto**, **CPU** or **GPU** and start a session. The phone compares sets of numbers from public Archive excerpts. No transcript or image is needed. Auto uses the native CPU because it was faster for typical packets on the Pixel 6a. GPU requests WebGPU and falls back to CPU if unavailable.
3. Sessions last up to five minutes. By default, switching apps or locking the phone stops work. To continue with the screen off, enable **Background sessions** in Settings and allow notifications. Start each session yourself. The notification shows a countdown and a **Stop** action. Battery Saver, an unplugged battery at or below 20%, a battery temperature at or above 38 °C or Android's moderate thermal status and above all stop work.
4. A submitted job is pending until Archive review. Both engines use the same matching lane and CPU leaderboard. A valid result can contain zero matches. The board may take another 30 seconds to show a credit.

The private HTTPS build uses the **live** Hub. Its contributions count. Use the isolated test build for development and score testing.

## Move a juicer

Recovery requires a Hub with recovery enabled. On a signed-in installation, stop work and choose **Settings → Juicer recovery → Create recovery code**. Save the code away from this phone. Generating a replacement invalidates the previous code.

On an unjoined installation, choose **Restore with recovery code**. The previous installation loses access. The tag, public name, credit and history stay with the same juicer. Start a new session only after checking the new device settings. Create a fresh recovery code after the move. If the connection drops, refresh on the receiving installation and retry there with the same code.

An invite starts a separate juicer. Never remove an existing installation’s only key without first saving a recovery code. There is no recovery by public name or tag.

## Build locally

Use Python 3, a JDK with Java 11 compilation support, Android SDK platform 36.1 and Build Tools 36.0.0. Set `JAVA_HOME` and `ANDROID_HOME` to the installed tools. From the app repository root run

```sh
python android/build.py
adb install -r target/squeeze-android-private.apk
```

The APK is signed locally with the Android debug key. Keep that key outside the repository. Reinstalling with the same key preserves local preferences. The Hub membership secret is encrypted with an app-specific Android Keystore key. Removing the app or forgetting the phone removes local access.

## Isolated device testing

After building the private APK, run `python android/check_ui.py` with Python Playwright and Chromium installed. It renders the packaged interface offline with synthetic account data. The checks cover both themes, five widths, background permission state, session and review feedback, and delayed profile loading. Use a physical device for Android notification and lifecycle tests.

`python android/build.py --test` produces `target/squeeze-android-test.apk` with a separate application ID and separate storage. The test build uses only `http://127.0.0.1:18791`. Forward this device port with ADB reverse to an isolated local Hub configured with browser matching enabled. Expose only the participant endpoints. Keep sync endpoints, the Archive and test controls off the phone.

Test each engine with a known public matching packet. Confirm the lease is returned on interruption and the job can be claimed again. Check the result against the Archive matcher. Before review, points must remain unchanged. Import the receipt twice and replay the impact event. Confirm one credit in history and on the weekly board. Check battery and heat cutoffs, reset any simulated battery state, and remove the temporary port mapping.
