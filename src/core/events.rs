/// Events sent from background tooling to the UI.
#[derive(Debug, Clone)]
pub enum AppEvent {
    Log(String),
    Status(String),
    BuildFinished { success: bool, message: String },
}
