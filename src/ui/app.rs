use std::path::PathBuf;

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
    current_file: Option<PathBuf>,
    is_dirty: bool,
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
            current_file: None,
            is_dirty: false,
            runtime,
        }
    }

    fn collect_background_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            self.state.apply(event);
        }
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };

        match std::fs::read_to_string(&path) {
            Ok(contents) => {
                self.editor_text = contents;
                self.current_file = Some(path.clone());
                self.is_dirty = false;
                self.state.status = format!("Opened {}", path.display());
                self.state.push_log(format!("Opened file: {}", path.display()));
            }
            Err(error) => {
                self.state.status = format!("Could not open file: {error}");
                self.state.push_log(format!("Open failed: {error}"));
            }
        }
    }

    fn save_file(&mut self) {
        if let Some(path) = self.current_file.clone() {
            self.write_file(path);
        } else {
            self.save_file_as();
        }
    }

    fn save_file_as(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name("untitled.txt")
            .save_file()
        else {
            return;
        };
        self.write_file(path);
    }

    fn write_file(&mut self, path: PathBuf) {
        match std::fs::write(&path, self.editor_text.as_bytes()) {
            Ok(()) => {
                self.current_file = Some(path.clone());
                self.is_dirty = false;
                self.state.status = format!("Saved {}", path.display());
                self.state.push_log(format!("Saved file: {}", path.display()));
            }
            Err(error) => {
                self.state.status = format!("Could not save file: {error}");
                self.state.push_log(format!("Save failed: {error}"));
            }
        }
    }

    fn new_file(&mut self) {
        self.editor_text.clear();
        self.current_file = None;
        self.is_dirty = false;
        self.state.status = "New file".to_owned();
        self.state.push_log("Created a new editor buffer.");
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_background_events();

        let open_shortcut = ctx.input(|input| {
            input.key_pressed(egui::Key::O) && input.modifiers.ctrl
        });
        let save_shortcut = ctx.input(|input| {
            input.key_pressed(egui::Key::S) && input.modifiers.ctrl
        });
        if open_shortcut {
            self.open_file();
        }
        if save_shortcut {
            self.save_file();
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Rust Android Studio");
                ui.separator();
                if ui.button("New").clicked() {
                    self.new_file();
                }
                if ui.button("Open").clicked() {
                    self.open_file();
                }
                if ui.button("Save").clicked() {
                    self.save_file();
                }
                if ui.button("Save As").clicked() {
                    self.save_file_as();
                }
                ui.separator();
                if ui.button("Build (next stage)").clicked() {
                    self.state.push_log("Gradle build orchestration is scheduled for a later stage.");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Windows • Stage 2");
                });
            });
        });

        egui::SidePanel::left("project_panel")
            .resizable(true)
            .default_width(190.0)
            .show(ctx, |ui| {
                ui.heading("Project");
                ui.separator();
                if let Some(path) = &self.current_file {
                    ui.label("Active file");
                    ui.monospace(path.display().to_string());
                } else {
                    ui.label("No file opened");
                    ui.label("Use Open to load a source file.");
                }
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
                    ui.separator();
                    ui.label(&self.state.status);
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
                let syntax = self
                    .current_file
                    .as_deref()
                    .and_then(syntax_name_for_path)
                    .unwrap_or_else(|| "Plain text".to_owned());
                ui.label(format!("Syntax: {syntax}"));
                if self.is_dirty {
                    ui.label("● Modified");
                }
            });
            ui.separator();
            let response = ui.add(
                egui::TextEdit::multiline(&mut self.editor_text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(24),
            );
            if response.changed() {
                self.is_dirty = true;
                self.state.status = "Modified".to_owned();
            }
        });

        // Keep the sender and runtime handle owned by the app; later stages use
        // them to launch Tokio tasks and forward output without blocking egui.
        let _ = (&self.event_tx, &self.runtime);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}
