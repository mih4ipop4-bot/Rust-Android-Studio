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

/// Finds the most recently modified APK produced for a build variant.
pub fn find_apk(project_dir: &Path, variant: &str) -> Option<std::path::PathBuf> {
    let output_dir = project_dir.join("app").join("build").join("outputs").join("apk").join(variant.to_ascii_lowercase());
    let entries = std::fs::read_dir(output_dir).ok()?;
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("apk")))
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some((modified, path))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

#[cfg(test)]
mod artifact_tests {
    use super::find_apk;
    use std::fs;

    #[test]
    fn finds_apk_in_variant_output_directory() {
        let root = std::env::temp_dir().join(format!("rustdroid-apk-test-{}", std::process::id()));
        let apk_dir = root.join("app/build/outputs/apk/debug");
        fs::create_dir_all(&apk_dir).expect("create test output directory");
        let apk = apk_dir.join("app-debug.apk");
        fs::write(&apk, b"test").expect("write test APK");
        assert_eq!(find_apk(&root, "Debug"), Some(apk.clone()));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_apk_returns_none() {
        let root = std::env::temp_dir().join(format!("rustdroid-apk-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert_eq!(find_apk(&root, "Release"), None);
    }
}
