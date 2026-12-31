/// Name of the Android Debug Bridge executable.
pub fn executable_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    }
}
