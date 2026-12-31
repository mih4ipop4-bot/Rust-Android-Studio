/// Events sent from background tooling to the UI.
#[derive(Debug, Clone)]
pub enum AppEvent {
    Log(String),
    Status(String),
    BuildOutput(String),
    BuildFinished { task: String, success: bool, message: String },
    DevicesFound { devices: Vec<crate::tooling::adb::AdbDevice>, message: String },
    LogcatLine(String),
    LogcatStopped(String),
}
