/// Name of the Android Debug Bridge executable.
pub fn executable_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    }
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
    use super::{AdbDevice, parse_devices};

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
    fn ignores_empty_device_list_and_daemon_messages() {
        assert!(parse_devices("* daemon started successfully *\nList of devices attached\n").is_empty());
    }
}
