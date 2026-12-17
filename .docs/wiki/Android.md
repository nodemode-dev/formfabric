# Android

FormFabric for Android (from v0.48.0, `ai.nodemode.formfabric`) is FormPDF's Android frame with FormFabric's names: a Kotlin app whose WebView shows FormFabric's own window, served by FormFabric's own service running inside the app through Chaquopy on 127.0.0.1, with the Rust engine built as a Python module for Android (without the optional wgpu solver). It needs Android 14 or later on 64-bit Arm. **In testing:** v0.48.0's checks did not build or run it, v0.48.1 fixed its build (Python's Android runtime fetched from Google's mirror when Maven Central refuses, pinned by fingerprint; the maturin version pydantic-core needs), and the release index lists `formfabric-0.48.1-android-arm64.apk`; nobody has run it on a device. `android/README.md` and `android/HASHOUT_LOG.md` are the shell's own notes.

## Layout

| Path | What lives there |
| --- | --- |
| `android/app/src/main/java/ai/nodemode/formfabric/MainActivity.kt` | the WebView, the form factor (`__FORM_PLATFORM__`), files in from VIEW and SEND (`content:` only, up to 1 GiB), files out through the save sheet (ACTION_CREATE_DOCUMENT), the bridge `FormfabricAndroid` |
| `android/app/src/main/java/ai/nodemode/formfabric/Engine.kt` | loads the data key, starts the service, publishes the address to `EngineProvider`, clears it when the engine stops or fails |
| `android/app/src/main/java/ai/nodemode/formfabric/Files.kt` | the app's data folder, the Inbox for shared files, copying out |
| `android/app/src/main/java/ai/nodemode/formfabric/Termux.kt`, `EngineProvider.kt`, `SecretKey.kt` | the family's shared files, unchanged but for the package line |
| `android/app/build.gradle.kts` | minSdk 34, targetSdk and compileSdk 35, `arm64-v8a`, Chaquopy 17.2.0 with Python 3.13 |
| `backend/formfabric_android.py` | the service's Android entry |
| `backend/requirements_android.txt` | the service's packages for Android |
| `frontend/src/ui/android.ts`, `frontend/src/ui/termux.ts` | the window's Android branch; the Termux agents tab |
| `setup/build_android`, `setup/android_wheels.py`, `setup/notices_android.py` | the build; the two wheels no index publishes (pydantic-core and `ffb-py`); the APK's notices |

## How the APK is built

```sh
export ANDROID_SDK_ROOT=/path/to/android-sdk
setup/build_android            # release-dist/formfabric-<version>-android-arm64.apk
```

It needs Java 17, the Android SDK (`ANDROID_SDK_ROOT` or `ANDROID_HOME`, with sdkmanager), Node 22, Python 3.13 as `python3.13` (Chaquopy's build Python must match the app's), and Rust with the `aarch64-linux-android` and `wasm32-unknown-unknown` targets; it installs the NDK unless `NDK_HOME` names one. It builds the in-page engine and the window, the two Android wheels, stages the service, the `formfabric` package and the window for Chaquopy, writes the APK's notices, then runs Gradle. The version defaults to `src-tauri/tauri.conf.json`'s. Signed with the release key when `FORMAI_ANDROID_KEYSTORE`, `FORMAI_ANDROID_KEYSTORE_PASSWORD`, `FORMAI_ANDROID_KEY_ALIAS` and `FORMAI_ANDROID_KEY_PASSWORD` are set (the `FORMFABRIC_ANDROID_` names also work), with the debug key otherwise.

In a release, formcompiler's `android` extra (experimental) runs `setup/build_android "$FORMCOMPILER_VERSION"` on ubuntu-24.04 with Python 3.13, Java 17 and the two Rust targets. A failed experimental extra does not block the desktop release. There is no Android workflow in this repository.

## What works and what does not

| Works (as written; untested on a device) | Desktop only |
| --- | --- |
| The whole window and garment engine: drafting, sewing, fabrics, bodies, the CPU solvers, animation, export | the GPU solver (the module is built without the `gpu` feature) |
| Opening `.ffbrc` and DXF from Files or Share | the terminal tab and Claude Code's chat |
| Saving through the save sheet (Save a Copy to the Device, every export) | Cursor and Antigravity |
| The Model Assistant, providers with keys sealed by an Android Keystore key | |
| Termux agents (Claude Code, Codex, OpenCode, Grok Build), Ollama by address | |

## Saving

Every save goes through ACTION_CREATE_DOCUMENT: File, Save a Copy to the Device... (an Android-only command) and every export hand the file to `MainActivity.kt`, which opens the system save sheet so the person picks the folder and the name.

## The contract

1. `Termux.kt`, `EngineProvider.kt` and `SecretKey.kt` are the family's shared files; change only their package line.
2. Files come in from `content:` addresses only.
3. If the Keystore key cannot unwrap the data key, the engine does not start and the app shows why.
4. Desktop-only commands are disabled on Android (for example Show Terminal and Claude Code check `onAndroid()`); a new one follows the same pattern.

## Related

[[Architecture]] · [[Manual-Android-and-Touch]] · [[Releasing]]
