use std::path::PathBuf;

/// Resolves the Android Emulator executable from the configured SDK.
pub fn executable_path() -> PathBuf {
    let executable = if cfg!(target_os = "windows") { "emulator.exe" } else { "emulator" };
    for variable in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(root) = std::env::var_os(variable) {
            let candidate = PathBuf::from(root).join("emulator").join(executable);
            if candidate.is_file() { return candidate; }
        }
    }
    if cfg!(target_os = "windows") {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local).join("Android").join("Sdk").join("emulator").join(executable);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from(executable)
}

/// Parses the output of `emulator -list-avds`, ignoring blank lines.
pub fn parse_avds(output: &str) -> Vec<String> {
    output.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::parse_avds;

    #[test]
    fn parses_avd_names_and_ignores_blank_lines() {
        assert_eq!(parse_avds("\nPixel_8_API_35\n  Medium_Phone_API_34  \n"), vec!["Pixel_8_API_35", "Medium_Phone_API_34"]);
    }

    #[test]
    fn empty_avd_output_returns_no_names() {
        assert!(parse_avds("  \n").is_empty());
    }
}
