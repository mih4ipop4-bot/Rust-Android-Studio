/// Events sent from background tooling to the UI.
#[derive(Debug, Clone)]
pub enum AppEvent {
    Log(String),
    Status(String),
    BuildOutput(String),
    BuildArtifactFound(Option<std::path::PathBuf>),
    TerminalOutput(String),
    TerminalFinished(String),
    BuildFinished { task: String, success: bool, message: String },
    DevicesFound { devices: Vec<crate::tooling::adb::AdbDevice>, message: String },
    DeviceInfoFound { serial: String, info: String, message: String },
    LogcatLine(String),
    LogcatStopped(String),
    AvdsFound { avds: Vec<String>, message: String },
    EmulatorFinished(String),
}
