# Rust Android Studio

A minimalist Windows desktop IDE for Android development, written in Rust.

## Stage 1 — MVP Foundation

The native desktop shell, non-blocking UI/event foundation, Ropey-backed editor buffer, Syntect syntax highlighting, and modular boundaries for Gradle, ADB, and emulator tooling are in place.

## Stage 2 — Editor and Android workflow

The current workspace includes:
- Create, open, save, and Save As for UTF-8 source/text files.
- `Ctrl+O` to open and `Ctrl+S` to save.
- Multi-document editor tabs with per-tab unsaved indicators; opening an already-open file switches to its existing tab.
- Project folder explorer with file opening and refresh.
- Syntax highlighting and line-number gutter.
- Find/Replace with occurrence count and Replace All (`Ctrl+F`).
- Debug/Release build variant selection for Gradle Build and Run.
- Resizable Project, Editor, Emulator, and Build Output panels.
- Asynchronous Gradle `assembleDebug` execution with live stdout/stderr streaming and active-task status (without fabricated percentage progress).
- ADB device discovery through `adb devices -l`.
- Android Virtual Device discovery through `emulator -list-avds`, with asynchronous Start/Stop controls and Windows process-tree termination.
- Device selection, including visible unauthorized/offline states.
- On-demand device details: manufacturer, model, Android release, and API level.
- Run action using Gradle `installDebug` and ADB to launch the selected package.
- Live ADB Logcat stream with Start/Stop controls and All, Debug, Info, Warn, and Error filters.
- Logcat output is capped to the latest 3,000 lines to keep the UI responsive.
- Build/task results and status messages in the UI.
- Automatic APK artifact discovery after successful Gradle builds, including nested product-flavor output folders; the resulting file path and file size are shown in Build Output with **Copy path** and **Show in Explorer** actions.
- Project-scoped command terminal with asynchronous execution and live output (Windows `cmd.exe`, Unix `sh`).
- Stop control for active Gradle Build/Run and terminal commands, including Windows process-tree termination.
- Build Output history is capped at 5,000 lines; terminal at 2,000 and Logcat at 3,000.

File operations currently use UTF-8 text. Binary files are not supported by the editor.

## Requirements

- Windows 10/11 (x64)
- Rust stable toolchain with Cargo
- JDK compatible with the Android project
- Android SDK and Android Gradle project wrapper
- Android SDK Platform-Tools (ADB)
- USB debugging enabled and authorized on a connected Android device, or a running emulator

ADB is resolved from `ANDROID_HOME` or `ANDROID_SDK_ROOT`, then the standard Windows SDK location under `%LOCALAPPDATA%\Android\Sdk\platform-tools`, and finally from `PATH`.

## Run the IDE

```powershell
cargo run
```

Open an Android project folder. In the Emulator panel, refresh the AVD list and start a configured virtual device, or refresh ADB to discover connected devices. Select an authorized device (state `device`), then use **Build** or **Run**.

## Verify

```powershell
cargo check --all-targets
cargo test --all-targets
```

GitHub Actions runs the checks on Windows for pushes and pull requests to `main`.

## Architecture

- `ui`: eframe/egui desktop shell, editor and panels
- `core`: application events and shared state
- `editor`: Ropey document buffer and Syntect syntax highlighting
- `tooling`: Gradle and ADB process integration
- `emulator`: Android SDK executable resolution, AVD discovery, and emulator process lifecycle

The UI does not wait synchronously for external build/device processes. Tooling work runs on Tokio and reports events through channels.

## Not implemented yet

Persistent interactive shell sessions and advanced emulator configuration remain future work. Emulator startup/stop and ADB integration are implemented; runtime validation on a physical Windows machine is still required.
