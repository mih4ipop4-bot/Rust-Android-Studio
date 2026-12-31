# Rust Android Studio

A minimalist Windows desktop IDE for Android development, written in Rust.

## Stage 1 — MVP Foundation

This first stage establishes the native desktop shell, a non-blocking UI/event foundation, a Ropey-backed editor buffer, Syntect language detection, and the initial modular boundaries for Gradle, ADB, and emulator tooling.

### Requirements

- Windows 10/11 (x64)
- Rust stable toolchain with Cargo
- For later Android builds: JDK, Android SDK, Gradle wrapper, and ADB

### Run

```powershell
cargo run
```

### Verify

```powershell
cargo check
cargo test
```

The GitHub Actions workflow runs the checks on Windows.

## Architecture

- `ui`: eframe/egui desktop shell and panels
- `core`: application events and shared state
- `editor`: Ropey document buffer and Syntect syntax lookup
- `tooling`: asynchronous Gradle and ADB process boundaries
- `emulator`: emulator lifecycle boundary

The UI never waits synchronously for external processes. Tooling work is designed to run on Tokio and report events through channels.

## Current scope

Stage 1 is the foundation only. Gradle execution, device management, logcat, and emulator video integration are follow-up stages.
