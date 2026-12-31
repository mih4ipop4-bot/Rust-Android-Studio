mod core;
mod editor;
mod emulator;
mod tooling;
mod ui;

use anyhow::Result;

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    // Keep the Tokio runtime alive for the lifetime of the desktop application.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let runtime_handle = runtime.handle().clone();

    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "Rust Android Studio",
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::app::StudioApp::new(
                cc,
                runtime_handle.clone(),
            )))
        }),
    )
    .map_err(|error| anyhow::anyhow!("Failed to launch Rust Android Studio: {error:?}"))?;

    Ok(())
}
