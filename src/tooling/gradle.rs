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
