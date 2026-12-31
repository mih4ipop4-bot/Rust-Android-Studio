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
            AppEvent::Status(message) => self.status = message,
            AppEvent::BuildFinished { success, message } => {
                self.status = if success { "Build successful" } else { "Build failed" }.to_owned();
                self.logs.push(message);
            },
        }
    }

    pub fn push_log(&mut self, message: impl Into<String>) {
        self.logs.push(message.into());
    }
}
