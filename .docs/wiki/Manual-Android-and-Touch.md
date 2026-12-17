# Android and Touch

FormFabric for Android (from v0.48.0) runs on tablets, Samsung DeX, Chromebooks and phones with Android 14 or newer (64-bit Arm). It is the same window and the same garment engine as on a computer, running inside the app. The Android app is **in testing**: v0.48.0's checks did not build it or run it on a device, v0.48.1 fixed its build, and it has not been run on a device.

## Install

1. Download `formfabric-<version>-android-arm64.apk` from FormFabric's release on formcompiler's release page ([[Getting-Started]]).
2. Open it on the device and allow the install.
3. The first start unpacks the engine and takes longer.

## Layouts

| Device | Layout |
| --- | --- |
| A wide screen with a mouse | the desktop layout |
| A tablet | a touch-sized layout |
| A phone | the pattern view first |

The full menu row shows on each.

## Files

- **Opening:** `.ffbrc` projects and DXF patterns open from Files or by Share to FormFabric (`content:` addresses only, up to 1 GiB each).
- **Saving:** every save goes out through Android's save sheet (ACTION_CREATE_DOCUMENT), where you choose the folder and the name: File, Save a Copy to the Device... and every export.

## Agents and assistants

- The Model Assistant works as on a computer, with keys kept encrypted in FormFabric's data folder by a key held in the Android Keystore.
- The dock's Termux agents tab lists those of Claude Code, Codex, OpenCode and Grok Build that Termux has, and starts them inside Termux. Termux needs two things once: FormFabric allowed to run commands in Termux, and `allow-external-apps=true` in `~/.termux/termux.properties`. Until then the tab explains the two steps.
- An Ollama tab reaches an Ollama server by its address, in Termux or on another computer, and lists its models.

## Desktop only

The terminal (Window, Show Terminal), Claude Code's chat and the Claude Code tab, Cursor and Antigravity, and the GPU solver.

## Related

[[User-Manual]] · [[Manual-Home-and-Files]] · [[Android]]
