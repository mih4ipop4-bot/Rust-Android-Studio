use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use tokio::runtime::Handle;

use crate::core::app_state::AppState;
use crate::core::events::AppEvent;
use crate::editor::syntax::syntax_name_for_path;

pub struct StudioApp {
    state: AppState,
    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    editor_text: String,
    runtime: Handle,
}

impl StudioApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, runtime: Handle) -> Self {
        let (event_tx, event_rx) = unbounded();
        let mut state = AppState::default();
        state.status = "Ready".to_owned();
        state.push_log("Rust Android Studio — MVP Foundation initialized.");

        Self {
            state,
            event_tx,
            event_rx,
            editor_text: String::from("// Welcome to Rust Android Studio\n"),
            runtime,
        }
    }

    fn collect_background_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            self.state.apply(event);
        }
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_background_events();

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Rust Android Studio");
                ui.separator();
                if ui.button("New file").clicked() {
                    self.editor_text.clear();
                    self.state.push_log("Created an empty editor buffer.");
                }
                if ui.button("Build (coming next stage)").clicked() {
                    self.state.push_log("Gradle build orchestration is scheduled for Stage 3.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Windows • MVP");
                });
            });
        });

        egui::SidePanel::left("project_panel")
            .resizable(true)
            .default_width(190.0)
            .show(ctx, |ui| {
                ui.heading("Project");
                ui.separator();
                ui.label("No project opened");
                ui.label("Open-project support is planned for the next stage.");
                ui.add_space(12.0);
                ui.heading("Tool windows");
                ui.label("Build");
                ui.label("Logcat");
                ui.label("Emulator");
            });

        egui::TopBottomPanel::bottom("console_panel")
            .resizable(true)
            .default_height(150.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Console");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Clear").clicked() {
                            self.state.logs.clear();
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.state.logs {
                            ui.monospace(line);
                        }
                    });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Editor");
                ui.separator();
                let syntax = syntax_name_for_path(std::path::Path::new("MainActivity.kt"))
                    .unwrap_or_else(|| "Plain text".to_owned());
                ui.label(format!("Syntax: {syntax}"));
            });
            ui.separator();
            ui.add(
                egui::TextEdit::multiline(&mut self.editor_text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(24),
            );
        });

        // Keep the sender and runtime handle owned by the app; later stages use
        // them to launch Tokio tasks and forward output without blocking egui.
        let _ = (&self.event_tx, &self.runtime);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}
