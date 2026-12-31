use std::path::Path;

/// Platform-specific Gradle wrapper executable name.
pub fn wrapper_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "gradlew.bat"
    } else {
        "./gradlew"
    }
}

/// Resolves the Gradle wrapper path inside an Android project.
pub fn wrapper_path(project_dir: &Path) -> std::path::PathBuf {
    project_dir.join(wrapper_name())
}

/// Reads the Android applicationId from the app module's Gradle configuration.
pub fn application_id(project_dir: &Path) -> Option<String> {
    let candidates = [
        project_dir.join("app").join("build.gradle.kts"),
        project_dir.join("app").join("build.gradle"),
    ];

    for path in candidates {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        for line in source.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with("applicationId") {
                continue;
            }
            let value = trimmed
                .split_once('=')
                .map(|(_, value)| value)
                .or_else(|| trimmed.split_once(char::is_whitespace).map(|(_, value)| value))?;
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if value.split('.').all(|part| {
                !part.is_empty()
                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            }) {
                return Some(value.to_owned());
            }
        }
    }
    None
}
