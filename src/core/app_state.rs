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
            AppEvent::BuildArtifactFound(_) => {},
            AppEvent::BuildOutput(message) => {
                if let Some(task) = message.trim_start().strip_prefix("> Task ") {
                    self.status = format!("Gradle: {task}");
                }
                self.push_log(message);
            },
            AppEvent::TerminalOutput(_) => {},
            AppEvent::TerminalFinished(message) => { self.status = message.clone(); self.push_log(message); },
            AppEvent::Status(message) => self.status = message,
            AppEvent::DevicesFound { message, .. } => self.push_log(message),
            AppEvent::DeviceInfoFound { message, .. } => self.push_log(message),
            AppEvent::AvdsFound { message, .. } => self.push_log(message),
            AppEvent::EmulatorFinished(message) => { self.status = message.clone(); self.push_log(message); },
            AppEvent::LogcatLine(_) => {},
            AppEvent::LogcatStopped(message) => { self.status = message.clone(); self.push_log(message); },
            AppEvent::BuildFinished { task, success, message } => {
                let outcome = if message.contains("cancelled by user") {
                    "cancelled"
                } else if success {
                    "successful"
                } else {
                    "failed"
                };
                self.status = format!("{task} {outcome}");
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
 
    #[test]
    fn cancelled_build_is_not_reported_as_failed() {
        use crate::core::events::AppEvent;

        let mut state = AppState::default();
        state.apply(AppEvent::BuildFinished {
            task: "Gradle build".to_owned(),
            success: false,
            message: "Process cancelled by user.".to_owned(),
        });

        assert_eq!(state.status, "Gradle build cancelled");
    }

    #[test]
    fn gradle_task_output_updates_status_without_fake_percentage() {
        use crate::core::events::AppEvent;

        let mut state = AppState::default();
        state.apply(AppEvent::BuildOutput("> Task :app:compileDebugKotlin".to_owned()));

        assert_eq!(state.status, "Gradle: :app:compileDebugKotlin");
        assert_eq!(state.logs.last().map(String::as_str), Some("> Task :app:compileDebugKotlin"));
    }
}
