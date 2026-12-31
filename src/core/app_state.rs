use super::events::AppEvent;

#[derive(Debug, Default)]
pub struct AppState {
    pub status: String,
    pub logs: Vec<String>,
}

impl AppState {
    pub fn apply(&mut self, event: AppEvent) {
        match event {
            AppEvent::Log(message) => self.logs.push(message),
            AppEvent::BuildOutput(message) => self.logs.push(message),
            AppEvent::TerminalOutput(_) => {},
            AppEvent::TerminalFinished(message) => { self.status = message.clone(); self.logs.push(message); },
            AppEvent::Status(message) => self.status = message,
            AppEvent::DevicesFound { message, .. } => self.logs.push(message),
            AppEvent::LogcatLine(_) => {},
            AppEvent::LogcatStopped(message) => { self.status = message.clone(); self.logs.push(message); },
            AppEvent::BuildFinished { task, success, message } => {
                self.status = format!("{} {}", task, if success { "successful" } else { "failed" });
                self.logs.push(message);
            },
        }
    }

    pub fn push_log(&mut self, message: impl Into<String>) {
        self.logs.push(message.into());
    }
}
