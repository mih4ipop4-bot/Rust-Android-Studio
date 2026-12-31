# Rust Android Studio

A minimalist Windows desktop IDE for Android development, written in Rust.

## Stage 1 — MVP Foundation

The native desktop shell, non-blocking UI/event foundation, Ropey-backed editor buffer, Syntect language detection, and modular boundaries for Gradle, ADB, and emulator tooling are in place.

## Stage 2 — Editor workflow

The editor now supports:
- Create a new text buffer.
- Open a text/source file through the native Windows file picker.
- Save and Save As through the native file picker.
- `Ctrl+O` to open and `Ctrl+S` to save.
- Active-file display, syntax identification by extension, and modified-state indication.
- Status and operation messages in the console.

File operations currently use UTF-8 text. Binary files are not supported by the editor.

## Requirements

- Windows 10/11 (x64)
- Rust stable toolchain with Cargo
- For Android builds in later stages: JDK, Android SDK, Gradle wrapper, and ADB

## Run

```powershell
cargo run
```

## Verify

```powershell
cargo check --all-targets
cargo test --all-targets
```

GitHub Actions runs the checks on Windows for pushes and pull requests to `main`.

## Architecture

- `ui`: eframe/egui desktop shell, editor and panels
- `core`: application events and shared state
- `editor`: Ropey document buffer and Syntect syntax lookup
- `tooling`: asynchronous Gradle and ADB process boundaries
- `emulator`: emulator lifecycle boundary

The UI is designed not to wait synchronously for external build/device processes. Tooling work will run on Tokio and report events through channels.

## Not implemented yet

Project-tree navigation, Gradle build execution, Android device discovery, Logcat streaming, and emulator management are planned for later stages.
