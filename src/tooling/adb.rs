/// Name of the Android Debug Bridge executable.
pub fn executable_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    }
}

/// Resolves ADB from the Android SDK environment before falling back to PATH.
pub fn executable_path() -> std::path::PathBuf {
    let executable = executable_name();
    for variable in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(sdk_root) = std::env::var_os(variable) {
            let candidate = std::path::PathBuf::from(sdk_root)
                .join("platform-tools")
                .join(executable);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    if cfg!(target_os = "windows") {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let candidate = std::path::PathBuf::from(local_app_data)
                .join("Android")
                .join("Sdk")
                .join("platform-tools")
                .join(executable);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    std::path::PathBuf::from(executable)
}


/// Extracts a concise device summary from the output of `adb shell getprop`.
pub fn parse_device_info(output: &str) -> String {
    let read = |key: &str| -> String {
        output.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            if name.trim().trim_start_matches('[').trim_end_matches(']') == key {
                Some(value.trim().trim_start_matches('[').trim_end_matches(']').to_owned())
            } else {
                None
            }
        }).filter(|value| !value.is_empty()).unwrap_or_else(|| "Unknown".to_owned())
    };
    let model = read("ro.product.model");
    let manufacturer = read("ro.product.manufacturer");
    let android = read("ro.build.version.release");
    let sdk = read("ro.build.version.sdk");
    format!("Device: {manufacturer} {model}\nAndroid: {android} (API {sdk})")
}

/// A device reported by `adb devices -l`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
}

/// Parses the tabular output of `adb devices -l`, ignoring its header and daemon notices.
pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            let state = fields.next()?;
            if serial == "List" || serial.starts_with('*') {
                return None;
            }
            Some(AdbDevice {
                serial: serial.to_owned(),
                state: state.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{AdbDevice, parse_device_info, parse_devices};

    #[test]
    fn parses_connected_and_unauthorized_devices() {
        let devices = parse_devices(
            "List of devices attached\nemulator-5554 device product:sdk\nR58N123 unauthorized usb:1-1\n",
        );
        assert_eq!(
            devices,
            vec![
                AdbDevice {
                    serial: "emulator-5554".to_owned(),
                    state: "device".to_owned(),
                },
                AdbDevice {
                    serial: "R58N123".to_owned(),
                    state: "unauthorized".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn parses_android_device_properties() {
        let properties = "[ro.product.model]: [Pixel 8]\n[ro.product.manufacturer]: [Google]\n[ro.build.version.release]: [15]\n[ro.build.version.sdk]: [35]\n";
        assert_eq!(
            parse_device_info(properties),
            "Device: Google Pixel 8\nAndroid: 15 (API 35)"
        );
    }

    #[test]
    fn missing_device_properties_are_reported_as_unknown() {
        assert_eq!(
            parse_device_info(""),
            "Device: Unknown Unknown\nAndroid: Unknown (API Unknown)"
        );
    }

    #[test]
    fn ignores_empty_device_list_and_daemon_messages() {
        assert!(parse_devices("* daemon started successfully *\nList of devices attached\n").is_empty());
    }
}
