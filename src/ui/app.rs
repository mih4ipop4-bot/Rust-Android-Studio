use std::path::PathBuf;

use crossbeam_channel::{Receiver, Sender, unbounded};
use eframe::egui;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;
use tokio::runtime::Handle;

use crate::core::app_state::AppState;
use crate::core::events::AppEvent;
use crate::editor::syntax::{highlighted_layout, syntax_name_for_path};

fn replace_all_matches(text: &str, query: &str, replacement: &str) -> (String, usize) {
    if query.is_empty() {
        return (text.to_owned(), 0);
    }
    let count = text.matches(query).count();
    (text.replace(query, replacement), count)
}

async fn terminate_child(child: &mut tokio::process::Child) {
    #[cfg(target_os = "windows")]
    if let Some(pid) = child.id() {
        let result = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output()
            .await;
        if result.is_err() || result.is_ok_and(|output| !output.status.success()) {
            let _ = child.kill().await;
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = child.kill().await;
    }

    let _ = child.wait().await;
}

async fn run_terminal_streaming(
    mut command: Command,
    working_dir: PathBuf,
    sender: Sender<AppEvent>,
    mut stop_rx: oneshot::Receiver<()>,
) {
    command
        .current_dir(working_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = sender.send(AppEvent::TerminalFinished(format!("Terminal failed to start: {error}")));
            return;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = sender.send(AppEvent::TerminalFinished("Terminal stdout unavailable.".to_owned()));
        return;
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = sender.send(AppEvent::TerminalFinished("Terminal stderr unavailable.".to_owned()));
        return;
    };

    let stdout_sender = sender.clone();
    let stdout_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if stdout_sender.send(AppEvent::TerminalOutput(line)).is_err() { break; }
        }
    });
    let stderr_sender = sender.clone();
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if stderr_sender.send(AppEvent::TerminalOutput(line)).is_err() { break; }
        }
    });

    let status = tokio::select! {
        status = child.wait() => match status {
            Ok(status) => format!("Terminal command exited with {status}."),
            Err(error) => format!("Terminal process error: {error}"),
        },
        _ = &mut stop_rx => {
            terminate_child(&mut child).await;
            "Terminal command cancelled.".to_owned()
        }
    };
    let _ = stdout_task.await;
    let _ = stderr_task.await;
    let message = status;
    let _ = sender.send(AppEvent::TerminalFinished(message));
}

async fn run_command_streaming(
    mut command: Command,
    sender: Sender<AppEvent>,
    mut stop_rx: oneshot::Receiver<()>,
) -> Result<std::process::ExitStatus, String> {
    command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = command.spawn().map_err(|error| format!("Could not start process: {error}"))?;
    let stdout = child.stdout.take().ok_or_else(|| "Process stdout unavailable.".to_owned())?;
    let stderr = child.stderr.take().ok_or_else(|| "Process stderr unavailable.".to_owned())?;

    let stdout_sender = sender.clone();
    let stdout_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if stdout_sender.send(AppEvent::BuildOutput(line)).is_err() { break; }
        }
    });
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if sender.send(AppEvent::BuildOutput(line)).is_err() { break; }
        }
    });

    let status = tokio::select! {
        status = child.wait() => status.map_err(|error| format!("Process wait failed: {error}"))?,
        _ = &mut stop_rx => {
            terminate_child(&mut child).await;
            return Err("Process cancelled by user.".to_owned());
        }
    };
    let _ = stdout_task.await;
    let _ = stderr_task.await;
    Ok(status)
}

pub struct StudioApp {
    show_find_replace: bool,
    find_query: String,
    replace_query: String,
    state: AppState,
    event_tx: Sender<AppEvent>,
    event_rx: Receiver<AppEvent>,
    editor_text: String,
    current_file: Option<PathBuf>,
    is_dirty: bool,
    open_tabs: Vec<EditorTab>,
    active_tab: usize,
    is_building: bool,
    build_variant: BuildVariant,
    last_built_apk: Option<PathBuf>,
    runtime: Handle,
    bottom_tab: BottomTab,
    project_root: Option<PathBuf>,
    project_entries: Vec<(PathBuf, usize, bool)>,
    adb_devices: Vec<crate::tooling::adb::AdbDevice>,
    selected_device: Option<String>,
    is_discovering_devices: bool,
    device_info: Option<(String, String)>,
    is_loading_device_info: bool,
    logcat_lines: Vec<String>,
    logcat_filter: LogcatFilter,
    logcat_stop_tx: Option<oneshot::Sender<()>>,
    is_logcat_running: bool,
    terminal_input: String,
    terminal_lines: Vec<String>,
    is_terminal_running: bool,
    active_process_stop_tx: Option<oneshot::Sender<()>>,
    active_process_launch_stop_tx: Option<oneshot::Sender<()>>,
    avds: Vec<String>,
    selected_avd: Option<String>,
    is_loading_avds: bool,
    is_emulator_running: bool,
    emulator_stop_tx: Option<oneshot::Sender<()>>,
}

#[derive(Debug, Clone)]
struct EditorTab {
    path: Option<PathBuf>,
    text: String,
    dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogcatFilter {
    All,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogcatFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Debug => "Debug",
            Self::Info => "Info",
            Self::Warn => "Warn",
            Self::Error => "Error",
        }
    }

    fn matches(self, line: &str) -> bool {
        if self == Self::All { return true; }
        let upper = line.to_ascii_uppercase();
        match self {
            Self::All => true,
            Self::Debug => upper.contains("/D") || upper.contains(" D "),
            Self::Info => upper.contains("/I") || upper.contains(" I "),
            Self::Warn => upper.contains("/W") || upper.contains(" W "),
            Self::Error => upper.contains("/E") || upper.contains(" E "),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuildVariant {
    Debug,
    Release,
}

impl BuildVariant {
    fn label(self) -> &'static str {
        match self { Self::Debug => "Debug", Self::Release => "Release" }
    }

    fn suffix(self) -> &'static str {
        match self { Self::Debug => "Debug", Self::Release => "Release" }
    }

    fn assemble_task(self) -> String {
        format!("assemble{}", self.suffix())
    }

    fn install_task(self) -> String {
        format!("install{}", self.suffix())
    }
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
            show_find_replace: false,
            find_query: String::new(),
            replace_query: String::new(),
            state,
            event_tx,
            event_rx,
            editor_text: String::from("// Welcome to Rust Android Studio\n"),
            current_file: None,
            is_dirty: false,
            open_tabs: vec![EditorTab { path: None, text: String::from("// Welcome to Rust Android Studio\n"), dirty: false }],
            active_tab: 0,
            is_building: false,
            build_variant: BuildVariant::Debug,
            last_built_apk: None,
            runtime,
            bottom_tab: BottomTab::Build,
            project_root: None,
            project_entries: Vec::new(),
            adb_devices: Vec::new(),
            selected_device: None,
            is_discovering_devices: false,
            device_info: None,
            is_loading_device_info: false,
            logcat_lines: Vec::new(),
            logcat_filter: LogcatFilter::All,
            logcat_stop_tx: None,
            is_logcat_running: false,
            terminal_input: String::new(),
            terminal_lines: Vec::new(),
            is_terminal_running: false,
            active_process_stop_tx: None,
            active_process_launch_stop_tx: None,
            avds: Vec::new(),
            selected_avd: None,
            is_loading_avds: false,
            is_emulator_running: false,
            emulator_stop_tx: None,
        }
    }

    fn collect_background_events(&mut self) {
        while let Ok(event) = self.event_rx.try_recv() {
            if let AppEvent::BuildArtifactFound(path) = &event {
                self.last_built_apk = path.clone();
                if let Some(path) = path {
                    self.state.push_log(format!("APK artifact: {}", path.display()));
                } else {
                    self.state.push_log("No APK artifact was found in the expected Gradle output folder.");
                }
            }
            if matches!(&event, AppEvent::BuildFinished { .. }) {
                self.is_building = false;
                self.active_process_stop_tx = None;
                self.active_process_launch_stop_tx = None;
            }
            if let AppEvent::AvdsFound { avds, .. } = &event {
                self.avds = avds.clone();
                self.is_loading_avds = false;
                if !self.selected_avd.as_ref().is_some_and(|name| self.avds.contains(name)) {
                    self.selected_avd = self.avds.first().cloned();
                }
            }
            if let AppEvent::DeviceInfoFound { serial, info, .. } = &event {
                self.device_info = Some((serial.clone(), info.clone()));
                self.is_loading_device_info = false;
            }
            if let AppEvent::DevicesFound { devices, .. } = &event {
                self.adb_devices = devices.clone();
                self.is_discovering_devices = false;
                let selected_is_available = self.selected_device.as_ref().is_some_and(|serial| {
                    self.adb_devices.iter().any(|device| device.serial == *serial && device.state == "device")
                });
                if !selected_is_available {
                    self.selected_device = self.adb_devices.iter()
                        .find(|device| device.state == "device")
                        .map(|device| device.serial.clone());
                }
            }
            match &event {
                AppEvent::LogcatLine(line) => {
                    self.logcat_lines.push(line.clone());
                    if self.logcat_lines.len() > 3000 {
                        let excess = self.logcat_lines.len() - 3000;
                        self.logcat_lines.drain(0..excess);
                    }
                }
                AppEvent::LogcatStopped(_) => {
                    self.is_logcat_running = false;
                    self.logcat_stop_tx = None;
                }
                AppEvent::TerminalOutput(line) => {
                    self.terminal_lines.push(line.clone());
                    if self.terminal_lines.len() > 2000 {
                        let excess = self.terminal_lines.len() - 2000;
                        self.terminal_lines.drain(0..excess);
                    }
                }
                AppEvent::TerminalFinished(_) => {
                    self.is_terminal_running = false;
                    self.active_process_stop_tx = None;
                },
                AppEvent::EmulatorFinished(_) => {
                    self.is_emulator_running = false;
                    self.emulator_stop_tx = None;
                },
                _ => {}
            }
            self.state.apply(event);
        }
    }

    fn request_open_file(&mut self) {
        self.open_file();
    }

    fn request_new_file(&mut self) {
        self.new_file();
    }

    fn refresh_adb_devices(&mut self) {
        if self.is_discovering_devices {
            return;
        }
        self.is_discovering_devices = true;
        self.state.status = "Searching for Android devices…".to_owned();
        let sender = self.event_tx.clone();
        self.runtime.spawn(async move {
            let result = Command::new(crate::tooling::adb::executable_path())
                .args(["devices", "-l"])
                .output()
                .await;
            let (devices, message) = match result {
                Ok(output) if output.status.success() => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let devices = crate::tooling::adb::parse_devices(&text);
                    let message = if devices.is_empty() {
                        "ADB: no Android devices detected.".to_owned()
                    } else {
                        format!("ADB: detected {} device(s).", devices.len())
                    };
                    (devices, message)
                }
                Ok(output) => {
                    let error = String::from_utf8_lossy(&output.stderr);
                    (Vec::new(), format!("ADB devices failed: {error}"))
                }
                Err(error) => (Vec::new(), format!("Could not launch ADB: {error}")),
            };
            let _ = sender.send(AppEvent::DevicesFound { devices, message });
        });
    }

    fn refresh_device_info(&mut self) {
        if self.is_loading_device_info { return; }
        let Some(serial) = self.selected_device.clone() else {
            self.state.status = "Select a connected Android device first.".to_owned();
            return;
        };
        if !self.adb_devices.iter().any(|device| device.serial == serial && device.state == "device") {
            self.state.status = "Device information requires an authorized device.".to_owned();
            return;
        }
        self.is_loading_device_info = true;
        let sender = self.event_tx.clone();
        let adb = crate::tooling::adb::executable_path();
        self.runtime.spawn(async move {
            let result = Command::new(adb)
                .args(["-s", serial.as_str(), "shell", "getprop"])
                .output().await;
            let (info, message) = match result {
                Ok(output) if output.status.success() => {
                    let props = String::from_utf8_lossy(&output.stdout);
                    let info = crate::tooling::adb::parse_device_info(&props);
                    (info, format!("ADB: device information received for {serial}."))
                }
                Ok(output) => (String::new(), format!("ADB getprop failed: {}", String::from_utf8_lossy(&output.stderr))),
                Err(error) => (String::new(), format!("Could not read device information: {error}")),
            };
            let _ = sender.send(AppEvent::DeviceInfoFound { serial, info, message });
        });
    }

    fn refresh_avds(&mut self) {
        if self.is_loading_avds { return; }
        self.is_loading_avds = true;
        let sender = self.event_tx.clone();
        let emulator = crate::emulator::manager::executable_path();
        self.runtime.spawn(async move {
            let result = Command::new(emulator).arg("-list-avds").output().await;
            let (avds, message) = match result {
                Ok(output) if output.status.success() => {
                    let names = String::from_utf8_lossy(&output.stdout);
                    let avds = crate::emulator::manager::parse_avds(&names);
                    let message = if avds.is_empty() { "Emulator: no AVDs configured.".to_owned() }
                        else { format!("Emulator: found {} AVD(s).", avds.len()) };
                    (avds, message)
                }
                Ok(output) => (Vec::new(), format!("AVD discovery failed: {}", String::from_utf8_lossy(&output.stderr))),
                Err(error) => (Vec::new(), format!("Could not launch Android Emulator: {error}")),
            };
            let _ = sender.send(AppEvent::AvdsFound { avds, message });
        });
    }

    fn start_emulator(&mut self) {
        if self.is_emulator_running { return; }
        let Some(avd) = self.selected_avd.clone() else {
            self.state.status = "Select an AVD before starting the emulator.".to_owned();
            return;
        };
        let executable = crate::emulator::manager::executable_path();
        let (stop_tx, mut stop_rx) = oneshot::channel();
        self.emulator_stop_tx = Some(stop_tx);
        self.is_emulator_running = true;
        self.state.status = format!("Starting emulator: {avd}…");
        let sender = self.event_tx.clone();
        self.runtime.spawn(async move {
            let mut child = match Command::new(executable).arg("-avd").arg(&avd)
                .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
                .kill_on_drop(true).spawn() {
                Ok(child) => child,
                Err(error) => {
                    let _ = sender.send(AppEvent::EmulatorFinished(format!("Emulator failed to start: {error}")));
                    return;
                }
            };
            let status = tokio::select! {
                result = child.wait() => match result {
                    Ok(status) => format!("Emulator process exited with {status}."),
                    Err(error) => format!("Emulator process error: {error}"),
                },
                _ = &mut stop_rx => {
                    terminate_child(&mut child).await;
                    "Emulator stopped.".to_owned()
                }
            };
            let _ = sender.send(AppEvent::EmulatorFinished(status));
        });
    }

    fn stop_emulator(&mut self) {
        if let Some(stop) = self.emulator_stop_tx.take() {
            let _ = stop.send(());
            self.state.status = "Stopping emulator…".to_owned();
        }
    }

    fn run_terminal_command(&mut self) {
        if self.is_terminal_running {
            return;
        }
        let command_text = self.terminal_input.trim().to_owned();
        if command_text.is_empty() {
            return;
        }
        let Some(project_root) = self.project_root.clone() else {
            self.terminal_lines.push("Open a project before running terminal commands.".to_owned());
            return;
        };

        self.terminal_lines.push(format!("> {command_text}"));
        self.terminal_input.clear();
        self.is_terminal_running = true;
        self.state.status = "Terminal command running…".to_owned();
        let (stop_tx, stop_rx) = oneshot::channel();
        self.active_process_stop_tx = Some(stop_tx);

        let mut command = if cfg!(target_os = "windows") {
            let mut command = Command::new("cmd.exe");
            command.args(["/C", command_text.as_str()]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", command_text.as_str()]);
            command
        };
        let sender = self.event_tx.clone();
        self.runtime.spawn(async move {
            run_terminal_streaming(command, project_root, sender, stop_rx).await;
        });
    }

    fn start_logcat(&mut self) {
        if self.is_logcat_running {
            return;
        }
        let Some(serial) = self.selected_device.clone() else {
            self.state.status = "Select an authorized Android device for Logcat.".to_owned();
            return;
        };
        if !self.adb_devices.iter().any(|device| device.serial == serial && device.state == "device") {
            self.state.status = "Selected device is not connected or authorized.".to_owned();
            return;
        }

        let (stop_tx, mut stop_rx) = oneshot::channel();
        self.logcat_stop_tx = Some(stop_tx);
        self.is_logcat_running = true;
        self.logcat_lines.clear();
        self.state.status = format!("Logcat connected: {serial}");
        self.state.push_log(format!("Starting Logcat for {serial}"));

        let sender = self.event_tx.clone();
        let adb = crate::tooling::adb::executable_path();
        self.runtime.spawn(async move {
            let spawn = Command::new(adb)
                .args(["-s", serial.as_str(), "logcat", "-v", "time"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn();

            let mut child = match spawn {
                Ok(child) => child,
                Err(error) => {
                    let _ = sender.send(AppEvent::LogcatStopped(format!("Could not start Logcat: {error}")));
                    return;
                }
            };

            let Some(stdout) = child.stdout.take() else {
                let _ = sender.send(AppEvent::LogcatStopped("ADB Logcat stdout unavailable.".to_owned()));
                return;
            };
            let Some(stderr) = child.stderr.take() else {
                let _ = sender.send(AppEvent::LogcatStopped("ADB Logcat stderr unavailable.".to_owned()));
                return;
            };

            let stdout_sender = sender.clone();
            let stdout_task = tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                loop {
                    match reader.next_line().await {
                        Ok(Some(line)) => {
                            if stdout_sender.send(AppEvent::LogcatLine(line)).is_err() { break; }
                        }
                        Ok(None) | Err(_) => break,
                    }
                }
            });
            let stderr_sender = sender.clone();
            let stderr_task = tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = stderr_sender.send(AppEvent::LogcatLine(format!("[ADB] {line}")));
                }
            });

            tokio::select! {
                _ = &mut stop_rx => {
                    let _ = child.kill().await;
                }
                status = child.wait() => {
                    if let Err(error) = status {
                        let _ = sender.send(AppEvent::LogcatLine(format!("[ADB] Logcat process error: {error}")));
                    }
                }
            }

            stdout_task.abort();
            stderr_task.abort();
            let _ = sender.send(AppEvent::LogcatStopped("Logcat stopped.".to_owned()));
        });
    }

    fn stop_logcat(&mut self) {
        if let Some(stop) = self.logcat_stop_tx.take() {
            let _ = stop.send(());
        }
    }

    fn stop_active_process(&mut self) {
        let mut requested = false;
        if let Some(stop) = self.active_process_stop_tx.take() {
            let _ = stop.send(());
            requested = true;
        }
        if let Some(stop) = self.active_process_launch_stop_tx.take() {
            let _ = stop.send(());
            requested = true;
        }
        if requested {
            self.state.status = "Stopping active process…".to_owned();
        }
    }

    fn start_gradle_build(&mut self) {
        let Some(project_root) = self.project_root.clone() else {
            self.state.status = "Open an Android project before building.".to_owned();
            return;
        };
        let wrapper = crate::tooling::gradle::wrapper_path(&project_root);
        if !wrapper.is_file() {
            self.state.status = "Gradle wrapper not found (gradlew.bat).".to_owned();
            self.state.push_log(format!("Build not started: missing {}", wrapper.display()));
            return;
        }
        if self.is_building {
            return;
        }

        self.is_building = true;
        let task = self.build_variant.assemble_task();
        let variant = self.build_variant.label().to_ascii_lowercase();
        self.last_built_apk = None;
        self.state.status = format!("Gradle {task} running…");
        let (stop_tx, stop_rx) = oneshot::channel();
        self.active_process_stop_tx = Some(stop_tx);
        self.state.push_log(format!("> Gradle: {task} ({})", project_root.display()));

        let sender = self.event_tx.clone();
        self.runtime.spawn(async move {
            let mut command = if cfg!(target_os = "windows") {
                let mut command = Command::new("cmd.exe");
                command.args(["/C", "gradlew.bat", task.as_str()]);
                command
            } else {
                let mut command = Command::new("./gradlew");
                command.arg(task.as_str());
                command
            };

            command.current_dir(&project_root);
            let result = run_command_streaming(command, sender.clone(), stop_rx).await;
            let (success, message) = match result {
                Ok(status) => (status.success(), format!("Gradle {task} exited with {status}.")),
                Err(error) => (false, error),
            };
            if success {
                let artifact = crate::tooling::gradle::find_apk(&project_root, &variant);
                let _ = sender.send(AppEvent::BuildArtifactFound(artifact));
            }
            let _ = sender.send(AppEvent::BuildFinished { task: "Gradle build".to_owned(), success, message });
        });
    }

    fn start_gradle_run(&mut self) {
        let Some(project_root) = self.project_root.clone() else {
            self.state.status = "Open an Android project before running.".to_owned();
            return;
        };
        let wrapper = crate::tooling::gradle::wrapper_path(&project_root);
        if !wrapper.is_file() {
            self.state.status = "Gradle wrapper not found (gradlew.bat).".to_owned();
            self.state.push_log(format!("Run not started: missing {}", wrapper.display()));
            return;
        }
        let Some(selected_device) = self.selected_device.clone() else {
            self.state.status = "Connect an Android device and refresh ADB devices before running.".to_owned();
            return;
        };
        if !self.adb_devices.iter().any(|device| device.serial == selected_device && device.state == "device") {
            self.state.status = "The selected Android device is not authorized or connected.".to_owned();
            return;
        }
        let Some(application_id) = crate::tooling::gradle::application_id(&project_root) else {
            self.state.status = "Could not find applicationId in app/build.gradle(.kts).".to_owned();
            self.state.push_log("Run aborted: Android applicationId was not found.");
            return;
        };
        if self.is_building {
            return;
        }

        self.is_building = true;
        self.state.status = "Installing Android app…".to_owned();
        let (stop_tx, stop_rx) = oneshot::channel();
        let (launch_stop_tx, launch_stop_rx) = oneshot::channel();
        self.active_process_stop_tx = Some(stop_tx);
        self.active_process_launch_stop_tx = Some(launch_stop_tx);
        let install_task = self.build_variant.install_task();
        let variant = self.build_variant.label().to_ascii_lowercase();
        self.last_built_apk = None;
        self.state.push_log(format!("> Gradle: {install_task} ({})", project_root.display()));

        let sender = self.event_tx.clone();
        self.runtime.spawn(async move {
            let mut gradle = if cfg!(target_os = "windows") {
                let mut command = Command::new("cmd.exe");
                command.args(["/C", "gradlew.bat", install_task.as_str()]);
                command
            } else {
                let mut command = Command::new("./gradlew");
                command.arg(install_task.as_str());
                command
            };
            gradle.current_dir(&project_root).env("ANDROID_SERIAL", &selected_device);
            let install = run_command_streaming(gradle, sender.clone(), stop_rx).await;
            let (success, details) = match install {
                Ok(status) => (status.success(), format!("Gradle {install_task} exited with {status}.")),
                Err(error) => (false, error),
            };

            let (success, message) = if success {
                let adb_name = crate::tooling::adb::executable_path();
                let mut launch = Command::new(adb_name);
                launch.args(["-s", selected_device.as_str(), "shell", "monkey", "-p", application_id.as_str(), "1"])
                    .current_dir(&project_root);
                match run_command_streaming(launch, sender.clone(), launch_stop_rx).await {
                    Ok(status) if status.success() => (true, format!("App installed and launch command sent.\n{details}")),
                    Ok(status) => (false, format!("APK installed, but ADB could not launch {application_id}: {status}\n{details}")),
                    Err(error) => (false, format!("APK installed, but ADB launch failed: {error}\n{details}")),
                }
            } else {
                (false, details)
            };
            if success {
                let artifact = crate::tooling::gradle::find_apk(&project_root, &variant);
                let _ = sender.send(AppEvent::BuildArtifactFound(artifact));
            }
            let _ = sender.send(AppEvent::BuildFinished { task: "Install & launch".to_owned(), success, message });
        });
    }

    fn open_project(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        self.project_root = Some(path.clone());
        self.refresh_project_tree();
        self.state.status = format!("Project opened: {}", path.display());
        self.state.push_log(format!("Project opened: {}", path.display()));
    }

    fn refresh_project_tree(&mut self) {
        self.project_entries.clear();
        let Some(root) = self.project_root.clone() else { return; };
        Self::collect_project_entries(&root, 0, &mut self.project_entries);
    }

    fn collect_project_entries(root: &std::path::Path, depth: usize, entries: &mut Vec<(PathBuf, usize, bool)>) {
        if depth > 4 || entries.len() >= 500 { return; }
        let Ok(read_dir) = std::fs::read_dir(root) else { return; };
        let mut children: Vec<_> = read_dir.filter_map(Result::ok).collect();
        children.sort_by_key(|entry| {
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            (!is_dir, entry.file_name().to_string_lossy().to_lowercase())
        });
        for entry in children {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name == "target" || name == "build" || name == ".gradle" {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            entries.push((path.clone(), depth, is_dir));
            if is_dir {
                Self::collect_project_entries(&path, depth + 1, entries);
            }
            if entries.len() >= 500 { break; }
        }
    }

    fn sync_active_tab(&mut self) {
        if let Some(tab) = self.open_tabs.get_mut(self.active_tab) {
            tab.path = self.current_file.clone();
            tab.text.clone_from(&self.editor_text);
            tab.dirty = self.is_dirty;
        }
    }

    fn activate_tab(&mut self, index: usize) {
        if index >= self.open_tabs.len() || index == self.active_tab { return; }
        self.sync_active_tab();
        self.active_tab = index;
        if let Some(tab) = self.open_tabs.get(index) {
            self.current_file = tab.path.clone();
            self.editor_text.clone_from(&tab.text);
            self.is_dirty = tab.dirty;
            self.state.status = self.current_file.as_ref()
                .map(|path| format!("Opened {}", path.display()))
                .unwrap_or_else(|| "Untitled buffer".to_owned());
        }
    }
 
    fn close_tab(&mut self, index: usize) {
        if self.open_tabs.len() <= 1 || index >= self.open_tabs.len() || self.open_tabs[index].dirty {
            return;
        }
        self.sync_active_tab();
        self.open_tabs.remove(index);
        if index < self.active_tab {
            self.active_tab -= 1;
        } else if index == self.active_tab {
            self.active_tab = self.active_tab.min(self.open_tabs.len() - 1);
            if let Some(tab) = self.open_tabs.get(self.active_tab) {
                self.current_file = tab.path.clone();
                self.editor_text.clone_from(&tab.text);
                self.is_dirty = tab.dirty;
            }
        }
        self.state.status = "Editor tab closed.".to_owned();
    }

    fn open_document_tab(&mut self, path: PathBuf, contents: String) {
        self.sync_active_tab();
        if let Some(index) = self.open_tabs.iter().position(|tab| tab.path.as_ref() == Some(&path)) {
            self.active_tab = index;
            if let Some(tab) = self.open_tabs.get(index) {
                self.editor_text.clone_from(&tab.text);
                self.current_file = tab.path.clone();
                self.is_dirty = tab.dirty;
            }
        } else {
            self.open_tabs.push(EditorTab { path: Some(path.clone()), text: contents, dirty: false });
            self.active_tab = self.open_tabs.len() - 1;
            self.editor_text = self.open_tabs[self.active_tab].text.clone();
            self.current_file = Some(path.clone());
            self.is_dirty = false;
        }
        self.state.status = format!("Opened {}", path.display());
        self.state.push_log(format!("Opened file: {}", path.display()));
    }

    fn load_project_file(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path) {
            Ok(contents) => self.open_document_tab(path, contents),
            Err(error) => {
                self.state.status = format!("Could not open file: {error}");
                self.state.push_log(format!("Open failed: {error}"));
            }
        }
    }

    fn open_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Source and text files", &["rs", "kt", "java", "xml", "gradle", "kts", "toml", "json", "txt", "md"])
            .pick_file()
        else { return; };
        match std::fs::read_to_string(&path) {
            Ok(contents) => self.open_document_tab(path, contents),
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
                self.sync_active_tab();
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
        self.sync_active_tab();
        self.open_tabs.push(EditorTab { path: None, text: String::new(), dirty: false });
        self.active_tab = self.open_tabs.len() - 1;
        self.editor_text.clear();
        self.current_file = None;
        self.is_dirty = false;
        self.state.status = "New file".to_owned();
        self.state.push_log("Created a new editor tab.");
    }

    fn render_project_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("PROJECT");
            if ui.small_button("Open").clicked() { self.open_project(); }
            if ui.small_button("↻").on_hover_text("Refresh project tree").clicked() { self.refresh_project_tree(); }
        });
        ui.separator();

        if let Some(root) = &self.project_root {
            ui.label(egui::RichText::new(root.file_name().unwrap_or_default().to_string_lossy()).strong());
            ui.label(egui::RichText::new(root.display().to_string()).small().color(egui::Color32::GRAY));
            ui.separator();
            let entries = self.project_entries.clone();
            let mut selected_file = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (path, depth, is_dir) in entries {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.horizontal(|ui| {
                        ui.add_space(depth as f32 * 12.0);
                        if is_dir {
                            ui.label("📁");
                            ui.label(name.as_ref());
                        } else {
                            let icon = match path.extension().and_then(|ext| ext.to_str()) {
                                Some("kt" | "java") => "◇",
                                Some("xml") => "▤",
                                Some("gradle" | "kts") => "⚙",
                                _ => "📄",
                            };
                            ui.label(icon);
                            if ui.selectable_label(self.current_file.as_ref() == Some(&path), name.as_ref()).clicked() {
                                selected_file = Some(path.clone());
                            }
                        }
                    });
                }
            });
            if let Some(path) = selected_file {
                self.load_project_file(path);
            }
        } else {
            ui.label("No project opened");
            ui.add_space(4.0);
            ui.label("Choose Open to select an Android project folder.");
        }

        ui.add_space(16.0);
        ui.heading("TOOL WINDOWS");
        ui.label("▸ Build");
        ui.label("▸ Logcat");
        ui.label("▸ Terminal");
        ui.label("▸ Emulator");
    }

    fn render_emulator_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("EMULATOR");
            let label = if self.is_loading_avds { "Loading…" } else { "↻ AVDs" };
            if ui.add_enabled(!self.is_loading_avds, egui::Button::new(label)).clicked() { self.refresh_avds(); }
            if ui.add_enabled(!self.is_emulator_running && self.selected_avd.is_some(), egui::Button::new("▶ Start")).clicked() { self.start_emulator(); }
            if ui.add_enabled(self.is_emulator_running, egui::Button::new("■ Stop")).clicked() { self.stop_emulator(); }
        });
        ui.separator();
        let mut selected_avd = self.selected_avd.clone().unwrap_or_default();
        egui::ComboBox::from_label("Virtual device")
            .selected_text(if selected_avd.is_empty() { "Select an AVD" } else { selected_avd.as_str() })
            .show_ui(ui, |ui| {
                for avd in &self.avds { ui.selectable_value(&mut selected_avd, avd.clone(), avd); }
            });
        self.selected_avd = if selected_avd.is_empty() { None } else { Some(selected_avd) };
        if self.avds.is_empty() {
            ui.label("No virtual devices listed. Select AVDs to discover configured Android emulators.");
        }
        ui.separator();
        ui.heading("CONNECTED DEVICES");
        ui.horizontal(|ui| {
            let label = if self.is_discovering_devices { "Searching…" } else { "↻ Refresh ADB" };
            if ui.add_enabled(!self.is_discovering_devices, egui::Button::new(label)).clicked() { self.refresh_adb_devices(); }
        });
        let devices = self.adb_devices.clone();
        let mut selected = self.selected_device.clone().unwrap_or_default();
        egui::ComboBox::from_label("Android device")
            .selected_text(if selected.is_empty() { "Select a device" } else { selected.as_str() })
            .show_ui(ui, |ui| {
                for device in &devices {
                    let label = format!("{} ({})", device.serial, device.state);
                    ui.add_enabled_ui(device.state == "device", |ui| { ui.selectable_value(&mut selected, device.serial.clone(), label); });
                }
            });
        self.selected_device = if selected.is_empty() { None } else { Some(selected) };
        let current_serial = self.selected_device.clone();
        if ui.add_enabled(current_serial.is_some() && !self.is_loading_device_info, egui::Button::new(if self.is_loading_device_info { "Reading…" } else { "Device info" })).clicked() {
            self.refresh_device_info();
        }
        if let Some((serial, info)) = &self.device_info {
            if current_serial.as_deref() == Some(serial.as_str()) {
                ui.label(egui::RichText::new(info).small());
            }
        }
        for device in &devices {
            let color = if device.state == "device" { egui::Color32::from_rgb(90, 190, 125) } else { egui::Color32::from_rgb(220, 160, 70) };
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("●").color(color));
                ui.label(&device.serial);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(&device.state); });
            });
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
                        ui.horizontal(|ui| {
                            if let Some(apk) = self.last_built_apk.clone() {
                                ui.label(format!("APK: {}", apk.display()));
                                if let Ok(metadata) = std::fs::metadata(&apk) {
                                    let size = metadata.len();
                                    let size_label = if size >= 1024 * 1024 {
                                        format!("{:.2} MiB", size as f64 / (1024.0 * 1024.0))
                                    } else if size >= 1024 {
                                        format!("{:.1} KiB", size as f64 / 1024.0)
                                    } else {
                                        format!("{size} B")
                                    };
                                    ui.label(format!("Size: {size_label}"));
                                }
                                if ui.button("Copy path").on_hover_text("Copy APK path").clicked() {
                                    ui.ctx().copy_text(apk.display().to_string());
                                }
                                if ui.button("Show in Explorer").clicked() {
                                    let _ = std::process::Command::new("explorer.exe")
                                        .arg(format!("/select,{}", apk.display()))
                                        .spawn();
                                }
                            } else {
                                ui.label("APK artifact: not available yet");
                            }
                        });
                        ui.separator();
                        ui.label("Build output");
                        egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                            for line in &self.state.logs {
                                ui.monospace(line);
                            }
                        });
                    }
                    BottomTab::Logcat => {
                        ui.horizontal(|ui| {
                            let device_label = self.selected_device.as_deref().unwrap_or("No device selected");
                            ui.label(format!("Device: {device_label}"));
                            if self.is_logcat_running {
                                if ui.button("■ Stop").clicked() { self.stop_logcat(); }
                            } else if ui.add_enabled(self.selected_device.is_some(), egui::Button::new("▶ Start")).clicked() {
                                self.start_logcat();
                            }
                            if ui.small_button("Clear").clicked() { self.logcat_lines.clear(); }
                        });
                        ui.horizontal(|ui| {
                            for filter in [LogcatFilter::All, LogcatFilter::Debug, LogcatFilter::Info, LogcatFilter::Warn, LogcatFilter::Error] {
                                if ui.selectable_label(self.logcat_filter == filter, filter.label()).clicked() {
                                    self.logcat_filter = filter;
                                }
                            }
                        });
                        ui.separator();
                        egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                            for line in &self.logcat_lines {
                                if self.logcat_filter.matches(line) {
                                    ui.monospace(line);
                                }
                            }
                        });
                    }
                    BottomTab::Terminal => {
                        let mut execute = false;
                        ui.horizontal(|ui| {
                            ui.label("Project terminal");
                            ui.add_enabled_ui(!self.is_terminal_running, |ui| {
                                let response = ui.add(
                                    egui::TextEdit::singleline(&mut self.terminal_input)
                                        .desired_width(ui.available_width() - 70.0)
                                        .hint_text("Enter a command…"),
                                );
                                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                                    execute = true;
                                }
                                if ui.button(if self.is_terminal_running { "Running…" } else { "Run" }).clicked() {
                                    execute = true;
                                }
                            });
                        });
                        if execute {
                            self.run_terminal_command();
                        }
                        ui.separator();
                        egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                            for line in &self.terminal_lines {
                                ui.monospace(line);
                            }
                        });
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
        let find_shortcut = ctx.input(|input| input.key_pressed(egui::Key::F) && input.modifiers.ctrl);
        if open_shortcut {
            self.request_open_file();
        }
        if save_shortcut {
            self.save_file();
        }
        if find_shortcut {
            self.show_find_replace = !self.show_find_replace;
        }

        egui::TopBottomPanel::top("main_toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🦀 RustDroid IDE");
                ui.separator();
                if ui.button("New").clicked() { self.request_new_file(); }
                if ui.button("Open").clicked() { self.request_open_file(); }
                if ui.button("Save").clicked() { self.save_file(); }
                if ui.button("Open Project").clicked() { self.open_project(); }
                ui.separator();
                egui::ComboBox::from_id_salt("build_variant")
                    .selected_text(format!("{} variant", self.build_variant.label()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.build_variant, BuildVariant::Debug, "Debug");
                        ui.selectable_value(&mut self.build_variant, BuildVariant::Release, "Release");
                    });
                let has_device = self.selected_device.as_ref().is_some_and(|serial| {
                    self.adb_devices.iter().any(|device| device.serial == *serial && device.state == "device")
                });
                if ui.add_enabled(!self.is_building && self.project_root.is_some() && has_device, egui::Button::new("▶ Run")).clicked() {
                    self.start_gradle_run();
                }
                let build_label = if self.is_building { "⚒ Working…" } else { "⚒ Build" };
                if ui.add_enabled(!self.is_building && self.project_root.is_some(), egui::Button::new(build_label)).clicked() {
                    self.start_gradle_build();
                }
                if ui.add_enabled(self.is_building || self.is_terminal_running, egui::Button::new("■ Stop")).clicked() {
                    self.stop_active_process();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("● {}", self.state.status)).color(if self.is_building { egui::Color32::from_rgb(220, 170, 80) } else { egui::Color32::from_rgb(90, 190, 125) }));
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
            ui.horizontal_wrapped(|ui| {
                let tab_labels: Vec<(usize, String, bool, bool)> = self.open_tabs.iter().enumerate().map(|(index, tab)| {
                    let name = tab.path.as_ref()
                        .and_then(|path| path.file_name())
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_else(|| "untitled".to_owned());
                    (index, name, tab.dirty, index == self.active_tab)
                }).collect();
                let mut activate = None;
                let mut close = None;
                for (index, name, dirty, active) in tab_labels {
                    let label = if dirty { format!("● {name}") } else { name };
                    ui.horizontal(|ui| {
                        if ui.selectable_label(active, label).clicked() { activate = Some(index); }
                        if ui.add_enabled(!dirty && self.open_tabs.len() > 1, egui::Button::new("×"))
                            .on_hover_text(if dirty { "Save this tab before closing" } else { "Close tab" })
                            .clicked() { close = Some(index); }
                    });
                }
                if let Some(index) = activate { self.activate_tab(index); }
                if let Some(index) = close { self.close_tab(index); }
            });
            ui.separator();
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
                if ui.button("Find / Replace").clicked() { self.show_find_replace = !self.show_find_replace; }
                let syntax = self.current_file.as_deref()
                    .and_then(syntax_name_for_path)
                    .unwrap_or_else(|| "Plain text".to_owned());
                ui.label(format!("Syntax: {syntax}"));
            });
            ui.separator();
            if self.show_find_replace {
                let mut replace_requested = false;
                ui.horizontal(|ui| {
                    ui.label("Find");
                    ui.add(egui::TextEdit::singleline(&mut self.find_query).desired_width(150.0).hint_text("Text to find"));
                    ui.label("Replace");
                    ui.add(egui::TextEdit::singleline(&mut self.replace_query).desired_width(150.0).hint_text("Replacement"));
                    let count = if self.find_query.is_empty() { 0 } else { self.editor_text.matches(&self.find_query).count() };
                    ui.label(format!("{count} match(es)"));
                    if ui.button("Replace all").clicked() { replace_requested = true; }
                    if ui.small_button("×").on_hover_text("Close find and replace").clicked() { self.show_find_replace = false; }
                });
                if replace_requested {
                    let (updated, count) = replace_all_matches(&self.editor_text, &self.find_query, &self.replace_query);
                    if count > 0 {
                        self.editor_text = updated;
                        self.is_dirty = true;
                        self.sync_active_tab();
                        self.state.status = format!("Replaced {count} occurrence(s).");
                    }
                }
            }
            let extension = self.current_file.as_deref()
                .and_then(|path| path.extension())
                .and_then(|extension| extension.to_str())
                .map(str::to_owned);
            let mut layouter = move |ui: &egui::Ui, text: &str, wrap_width: f32| {
                let job = highlighted_layout(text, extension.as_deref(), wrap_width);
                ui.fonts(|fonts| fonts.layout_job(job))
            };
            let line_count = self.editor_text.split('\n').count().max(1);
            let mut editor_changed = false;
            egui::ScrollArea::vertical()
                .id_salt("source_editor_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            for line_number in 1..=line_count {
                                ui.add_sized(
                                    [34.0, 18.0],
                                    egui::Label::new(
                                        egui::RichText::new(line_number.to_string())
                                            .monospace()
                                            .color(egui::Color32::from_gray(105)),
                                    )
                                    .selectable(false),
                                );
                            }
                        });
                        let editor_width = ui.available_width().max(300.0);
                        let editor_response = ui.add_sized(
                            [editor_width, (line_count.max(24) as f32) * 18.0],
                            egui::TextEdit::multiline(&mut self.editor_text)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(editor_width)
                                .desired_rows(line_count.max(24))
                                .layouter(&mut layouter)
                                .lock_focus(true),
                        );
                        editor_changed = editor_response.changed();
                    });
                });
            if editor_changed {
                self.is_dirty = true;
                self.state.status = "Modified".to_owned();
                self.sync_active_tab();
            }
        });


        let _ = (&self.event_tx, &self.runtime);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}


#[cfg(test)]
mod logcat_filter_tests {
    use super::LogcatFilter;

    #[test]
    fn filters_android_log_levels() {
        assert!(LogcatFilter::Debug.matches("12-31 10:00:00.000  123  123 D Sample: debug"));
        assert!(LogcatFilter::Info.matches("12-31 10:00:00.000  123  123 I Sample: info"));
        assert!(LogcatFilter::Warn.matches("12-31 10:00:00.000  123  123 W Sample: warning"));
        assert!(LogcatFilter::Error.matches("12-31 10:00:00.000  123  123 E Sample: error"));
    }

    #[test]
    fn all_filter_accepts_any_log_line() {
        assert!(LogcatFilter::All.matches("arbitrary log output"));
    }

    #[test]
    fn level_filters_reject_other_levels() {
        let debug_line = "12-31 10:00:00.000  123  123 D Sample: debug";
        assert!(!LogcatFilter::Error.matches(debug_line));
        assert!(!LogcatFilter::Warn.matches(debug_line));
    }
}


#[cfg(test)]
mod find_replace_tests {
    use super::replace_all_matches;

    #[test]
    fn replaces_all_matching_occurrences() {
        let (updated, count) = replace_all_matches("hello world hello", "hello", "hi");
        assert_eq!(updated, "hi world hi");
        assert_eq!(count, 2);
    }

    #[test]
    fn empty_search_does_not_modify_text() {
        let (updated, count) = replace_all_matches("keep this", "", "x");
        assert_eq!(updated, "keep this");
        assert_eq!(count, 0);
    }

    #[test]
    fn no_match_keeps_original_text() {
        let (updated, count) = replace_all_matches("hello", "bye", "hi");
        assert_eq!(updated, "hello");
        assert_eq!(count, 0);
    }
}


#[cfg(test)]
mod build_variant_tests {
    use super::BuildVariant;

    #[test]
    fn debug_variant_uses_debug_gradle_tasks() {
        assert_eq!(BuildVariant::Debug.assemble_task(), "assembleDebug");
        assert_eq!(BuildVariant::Debug.install_task(), "installDebug");
    }

    #[test]
    fn release_variant_uses_release_gradle_tasks() {
        assert_eq!(BuildVariant::Release.assemble_task(), "assembleRelease");
        assert_eq!(BuildVariant::Release.install_task(), "installRelease");
    }
}
