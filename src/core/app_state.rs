use super::events::AppEvent;

#[derive(Debug, Default)]
pub struct AppState {
    pub status: String,
    pub logs: Vec<String>,
}

impl AppState {
    pub fn apply(&mut self, event: AppEvent) {
        match event {
            AppEvent::Log(message) => self.push_log(message),
            AppEvent::BuildOutput(message) => self.push_log(message),
            AppEvent::TerminalOutput(_) => {},
            AppEvent::TerminalFinished(message) => { self.status = message.clone(); self.push_log(message); },
            AppEvent::Status(message) => self.status = message,
            AppEvent::DevicesFound { message, .. } => self.push_log(message),
            AppEvent::LogcatLine(_) => {},
            AppEvent::LogcatStopped(message) => { self.status = message.clone(); self.push_log(message); },
            AppEvent::BuildFinished { task, success, message } => {
                self.status = format!("{} {}", task, if success { "successful" } else { "failed" });
                self.push_log(message);
            },
        }
    }

    pub fn push_log(&mut self, message: impl Into<String>) {
        const MAX_LOG_LINES: usize = 5000;
        self.logs.push(message.into());
        if self.logs.len() > MAX_LOG_LINES {
            let excess = self.logs.len() - MAX_LOG_LINES;
            self.logs.drain(0..excess);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::AppState;

    #[test]
    fn log_history_is_bounded() {
        let mut state = AppState::default();
        for index in 0..5100 {
            state.push_log(format!("line {index}"));
        }

        assert_eq!(state.logs.len(), 5000);
        assert_eq!(state.logs.first().map(String::as_str), Some("line 100"));
        assert_eq!(state.logs.last().map(String::as_str), Some("line 5099"));
    }
}
