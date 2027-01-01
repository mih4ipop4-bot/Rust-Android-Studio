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
///
/// Gradle may place flavored APKs in nested directories (for example
/// `outputs/apk/demo/debug/`), so the variant directory is searched recursively.
pub fn find_apk(project_dir: &Path, variant: &str) -> Option<std::path::PathBuf> {
    let output_dir = project_dir
        .join("app")
        .join("build")
        .join("outputs")
        .join("apk");
    let variant = variant.to_ascii_lowercase();

    let mut pending = vec![(output_dir, 0usize)];
    let mut newest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    const MAX_DEPTH: usize = 8;

    while let Some((directory, depth)) = pending.pop() {
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };

            if file_type.is_dir() && depth < MAX_DEPTH {
                pending.push((path, depth + 1));
                continue;
            }

            if !file_type.is_file()
                || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
                || !path
                    .parent()
                    .and_then(|parent| parent.strip_prefix(project_dir.join("app/build/outputs/apk")).ok())
                    .is_some_and(|relative| {
                        relative
                            .components()
                            .any(|component| component.as_os_str().to_string_lossy().eq_ignore_ascii_case(&variant))
                    })
            {
                continue;
            }

            let Some(modified) = entry.metadata().ok().and_then(|metadata| metadata.modified().ok()) else {
                continue;
            };

            if newest.as_ref().is_none_or(|(current, _)| modified > *current) {
                newest = Some((modified, path));
            }
        }
    }

    newest.map(|(_, path)| path)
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
    fn finds_flavored_apk_in_nested_variant_directory() {
        let root = std::env::temp_dir().join(format!("rustdroid-apk-flavor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let apk_dir = root.join("app/build/outputs/apk/demo/debug");
        fs::create_dir_all(&apk_dir).expect("create flavored output directory");
        let apk = apk_dir.join("app-demo-debug.apk");
        fs::write(&apk, b"test").expect("write flavored APK");
        assert_eq!(find_apk(&root, "Debug"), Some(apk));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_apk_returns_none() {
        let root = std::env::temp_dir().join(format!("rustdroid-apk-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert_eq!(find_apk(&root, "Release"), None);
    }
}

#[cfg(test)]
mod application_id_tests {
    use super::application_id;
    use std::fs;

    fn test_project(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "rustdroid-application-id-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("app")).expect("create app module");
        root
    }

    #[test]
    fn reads_application_id_from_kotlin_gradle_file() {
        let root = test_project("kotlin");
        fs::write(
            root.join("app/build.gradle.kts"),
            "android {\n    defaultConfig {\n        applicationId = \"ro.example.demo\"\n    }\n}\n",
        )
        .expect("write Kotlin Gradle file");

        assert_eq!(application_id(&root).as_deref(), Some("ro.example.demo"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn reads_application_id_from_groovy_gradle_file() {
        let root = test_project("groovy");
        fs::write(
            root.join("app/build.gradle"),
            "android {\n    defaultConfig {\n        applicationId \"ro.example.legacy\"\n    }\n}\n",
        )
        .expect("write Groovy Gradle file");

        assert_eq!(application_id(&root).as_deref(), Some("ro.example.legacy"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ignores_invalid_application_id_values() {
        let root = test_project("invalid");
        fs::write(
            root.join("app/build.gradle"),
            "defaultConfig {\n    applicationId = \"ro..invalid\"\n}\n",
        )
        .expect("write invalid Gradle file");

        assert_eq!(application_id(&root), None);
        let _ = fs::remove_dir_all(root);
    }
}
