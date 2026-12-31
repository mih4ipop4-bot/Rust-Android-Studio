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
    bottom_tab: BottomTab,
    pending_action: Option<PendingAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingAction {
    NewFile,
    OpenFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    Build,
    Logcat,
    Terminal,
}

impl StudioApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, runtime: Handle) -> Self {
        let (event_tx, event_rx) = unbounded();
        let mut state = AppState::default();
        state.status = "Ready".to_owned();
        state.push_log("Rust Android Studio — editor workspace initialized.");

        Self {
            state,
            event_tx,
            event_rx,
            editor_text: String::from("// Welcome to Rust Android Studio\n"),
            current_file: None,
            is_dirty: false,
            runtime,
            bottom_tab: BottomTab::Build,
            pending_action: None,
        }
    }

    fn collect_background_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            self.state.apply(event);
        }
    }

    fn request_open_file(&mut self) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::OpenFile);
        } else {
            self.open_file();
        }
    }

    fn request_new_file(&mut self) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::NewFile);
        } else {
            self.new_file();
        }
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Source and text files", &["rs", "kt", "java", "xml", "gradle", "kts", "toml", "json", "txt", "md"])
            .pick_file()
        else {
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

    fn render_project_panel(&self, ui: &mut egui::Ui) {
        ui.heading("PROJECT");
        ui.separator();
        if let Some(path) = &self.current_file {
            ui.horizontal(|ui| {
                ui.label("📁");
                ui.strong(path.parent().unwrap_or_else(|| std::path::Path::new(".")).display().to_string());
            });
            ui.indent("active_file_tree", |ui| {
                ui.label("📄");
                ui.label(path.file_name().unwrap_or_default().to_string_lossy());
            });
        } else {
            ui.label("📁  No project opened");
            ui.add_space(4.0);
            ui.label("Open a source file to begin editing.");
        }
        ui.add_space(16.0);
        ui.heading("TOOL WINDOWS");
        ui.label("▸ Build");
        ui.label("▸ Logcat");
        ui.label("▸ Terminal");
        ui.label("▸ Emulator");
    }

    fn render_emulator_panel(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("EMULATOR");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label("Not connected");
            });
        });
        ui.separator();
        ui.vertical_centered(|ui| {
            ui.add_space(42.0);
            ui.label(egui::RichText::new("▯").size(76.0).color(egui::Color32::from_gray(110)));
            ui.add_space(8.0);
            ui.heading("Android Emulator");
            ui.label("No virtual device selected");
            ui.add_space(12.0);
            ui.label("Device discovery and emulator controls");
            ui.label("will be enabled in a later stage.");
        });
    }

    fn render_unsaved_changes_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_action else { return; };
        let mut open = true;
        let mut save_and_continue = false;
        let mut discard = false;
        let mut cancel = false;

        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("This file has unsaved changes. Save them before continuing?");
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() { save_and_continue = true; }
                    if ui.button("Discard").clicked() { discard = true; }
                    if ui.button("Cancel").clicked() { cancel = true; }
                });
            });

        if save_and_continue {
            self.save_file();
            if !self.is_dirty {
                self.pending_action = None;
                self.perform_pending_action(action);
            }
        } else if discard {
            self.pending_action = None;
            self.perform_pending_action(action);
        } else if cancel || !open {
            self.pending_action = None;
        }
    }

    fn perform_pending_action(&mut self, action: PendingAction) {
        match action {
            PendingAction::NewFile => self.new_file(),
            PendingAction::OpenFile => self.open_file(),
        }
    }

    fn render_bottom_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom_tools")
            .resizable(true)
            .default_height(172.0)
            .min_height(100.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (BottomTab::Build, "Build Output"),
                        (BottomTab::Logcat, "Logcat"),
                        (BottomTab::Terminal, "Terminal"),
                    ] {
                        if ui.selectable_label(self.bottom_tab == tab, label).clicked() {
                            self.bottom_tab = tab;
                        }
                    }
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.state.logs.clear();
                        }
                    });
                });
                ui.separator();
                match self.bottom_tab {
                    BottomTab::Build => {
                        ui.label("Build output");
                        egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                            for line in &self.state.logs {
                                ui.monospace(line);
                            }
                        });
                    }
                    BottomTab::Logcat => {
                        ui.label("Logcat is waiting for an Android device connection.");
                    }
                    BottomTab::Terminal => {
                        ui.label("Terminal integration is planned for a later stage.");
                    }
                }
            });
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.collect_background_events();

        let open_shortcut = ctx.input(|input| input.key_pressed(egui::Key::O) && input.modifiers.ctrl);
        let save_shortcut = ctx.input(|input| input.key_pressed(egui::Key::S) && input.modifiers.ctrl);
        if open_shortcut {
            self.request_open_file();
        }
        if save_shortcut {
            self.save_file();
        }

        egui::TopBottomPanel::top("main_toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🦀 RustDroid IDE");
                ui.separator();
                if ui.button("New").clicked() { self.request_new_file(); }
                if ui.button("Open").clicked() { self.request_open_file(); }
                if ui.button("Save").clicked() { self.save_file(); }
                ui.separator();
                let _ = ui.add_enabled(false, egui::Button::new("▶ Run"));
                let _ = ui.add_enabled(false, egui::Button::new("⚒ Build"));
                let _ = ui.add_enabled(false, egui::Button::new("■ Stop"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("● Ready").color(egui::Color32::from_rgb(90, 190, 125)));
                });
            });
        });

        egui::TopBottomPanel::top("breadcrumb_bar").show(ctx, |ui| {
            let location = self.current_file.as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "No file selected".to_owned());
            ui.label(format!("Workspace  ›  {location}"));
        });

        self.render_bottom_panel(ctx);

        egui::SidePanel::left("project_panel")
            .resizable(true)
            .default_width(215.0)
            .min_width(155.0)
            .show(ctx, |ui| self.render_project_panel(ui));

        egui::SidePanel::right("emulator_panel")
            .resizable(true)
            .default_width(300.0)
            .min_width(220.0)
            .show(ctx, |ui| self.render_emulator_panel(ui));

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                let name = self.current_file.as_ref()
                    .and_then(|path| path.file_name())
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| "untitled".to_owned());
                ui.label("▰");
                ui.strong(name);
                if self.is_dirty {
                    ui.label(egui::RichText::new("●").color(egui::Color32::from_rgb(230, 170, 70)));
                }
                ui.separator();
                let syntax = self.current_file.as_deref()
                    .and_then(syntax_name_for_path)
                    .unwrap_or_else(|| "Plain text".to_owned());
                ui.label(format!("Syntax: {syntax}"));
            });
            ui.separator();
            let response = ui.add(
                egui::TextEdit::multiline(&mut self.editor_text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(24)
                    .lock_focus(true),
            );
            if response.changed() {
                self.is_dirty = true;
                self.state.status = "Modified".to_owned();
            }
        });

        self.render_unsaved_changes_dialog(ctx);

        let _ = (&self.event_tx, &self.runtime);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}
