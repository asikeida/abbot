//! Recovery runs only during idle device discovery. Never retry an input command.
use crate::device::{adb, list_devices, run_command, LIBUSB};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{atomic::Ordering, LazyLock, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Recovery {
    empty: u8,
    attempts: u8,
    next: Option<Instant>,
    persisted: Option<bool>,
    initialized: bool,
    validated: bool,
    usb: bool,
}
static STATE: LazyLock<Mutex<Recovery>> = LazyLock::new(Default::default);

impl Recovery {
    fn ready(&mut self, now: Instant) -> bool {
        self.empty = self.empty.saturating_add(1);
        self.empty >= 2 && self.next.is_none_or(|until| now >= until)
    }
    fn defer(&mut self, now: Instant, secs: u64) {
        self.next = Some(now + Duration::from_secs(secs));
    }
    fn retry(&mut self, now: Instant, current: bool) -> bool {
        // Reopen a previously successful backend once after a disconnect.
        let mode = if self.attempts == 0 && self.validated {
            self.persisted.unwrap_or(!current)
        } else {
            !current
        };
        self.attempts = self.attempts.saturating_add(1);
        self.empty = 0;
        self.defer(
            now,
            match self.attempts {
                1 => 10,
                2 => 30,
                _ => 120,
            },
        );
        mode
    }
}
fn custom() -> bool {
    [
        "ADB_LIBUSB",
        "ADB_SERVER_SOCKET",
        "ANDROID_ADB_SERVER_ADDRESS",
        "ANDROID_ADB_SERVER_PORT",
        "ADB_SERVER_PORT",
    ]
    .iter()
    .any(|k| std::env::var_os(k).is_some())
}
fn has_interface(data: &[u8]) -> bool {
    // Hardware class IDs are independent of the Windows display language.
    let s = String::from_utf8_lossy(data)
        .replace('\0', "")
        .to_ascii_lowercase();
    s.contains("class_ff&subclass_42&prot_01") || s.contains("adb interface")
}
fn present() -> bool {
    use std::os::windows::process::CommandExt;
    let Some(root) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let mut cmd = Command::new(Path::new(&root).join("System32/pnputil.exe"));
    cmd.creation_flags(0x08000000).args([
        "/enum-devices",
        "/connected",
        "/bus",
        "USB",
        "/deviceids",
    ]);
    run_command(cmd, Duration::from_secs(4)).is_ok_and(|data| has_interface(&data))
}
fn parse_status(s: &str, expected: &Path) -> Option<bool> {
    let get = |key: &str| s.lines().find_map(|line| line.strip_prefix(key));
    let exe: String = serde_json::from_str(get("executable_absolute_path: ")?).ok()?;
    if !expected.to_str()?.eq_ignore_ascii_case(&exe) {
        return None;
    }
    match get("usb_backend: ")? {
        "LIBUSB" => Some(true),
        "LIBADBUSB" => Some(false),
        _ => None,
    }
}
fn owned_mode() -> Option<bool> {
    let expected = std::env::current_exe()
        .ok()?
        .with_file_name("platform-tools")
        .join("adb.exe");
    let data = adb("", &["server-status"]).ok()?;
    parse_status(std::str::from_utf8(&data).ok()?, &expected)
}
pub fn discover(dir: &Path, epoch: u64) -> Result<(Vec<String>, &'static str), String> {
    let mut state = STATE.lock().unwrap();
    crate::check(epoch)?;
    if custom() {
        return Ok((list_devices()?, ""));
    }
    if !state.initialized {
        state.initialized = true;
        state.persisted = fs::read_to_string(dir.join("usb-mode"))
            .ok()
            .and_then(|s| s.parse().ok());
        LIBUSB.store(state.persisted.unwrap_or(true), Ordering::SeqCst);
    }
    let rows = list_devices()?;
    if !rows.is_empty() {
        state.empty = 0;
        if !state.usb {
            state.validated = false;
        }
        state.usb = rows
            .iter()
            .any(|r| r.split_whitespace().any(|v| v.starts_with("usb:")));
        return Ok((rows, ""));
    }
    let now = Instant::now();
    state.usb = false;
    if !state.ready(now) {
        return Ok((
            rows,
            if state.attempts > 0 {
                "正在自动重连"
            } else {
                ""
            },
        ));
    }
    if !present() {
        state.attempts = 0;
        state.defer(now, 5);
        return Ok((rows, ""));
    }
    state.defer(now, 15);
    let Some(current) = owned_mode() else {
        return Ok((rows, "请检查其他调试工具"));
    };
    // Devices can arrive while probing Windows. Even offline/unauthorized rows veto restart.
    let latest = list_devices()?;
    if !latest.is_empty() {
        return Ok((latest, ""));
    }
    crate::check(epoch)?;
    if crate::ACTIVE.load(Ordering::SeqCst) {
        return Ok((latest, ""));
    }
    let mode = state.retry(now, current);
    adb("", &["kill-server"])?;
    LIBUSB.store(mode, Ordering::SeqCst);
    adb("", &["start-server"])?;
    Ok((
        vec![],
        if mode == current {
            "正在恢复手机连接"
        } else {
            "正在尝试兼容模式"
        },
    ))
}
pub fn remember(dir: &Path, epoch: u64) {
    if custom() {
        return;
    }
    let mut state = STATE.lock().unwrap();
    if !state.usb
        || (state.validated && state.empty == 0 && state.attempts == 0 && state.next.is_none())
    {
        return;
    }
    if crate::check(epoch).is_err() {
        return;
    }
    let Some(mode) = owned_mode() else { return };
    LIBUSB.store(mode, Ordering::SeqCst);
    if state.persisted != Some(mode)
        && fs::create_dir_all(dir)
            .and_then(|_| fs::write(dir.join("usb-mode"), mode.to_string()))
            .is_ok()
    {
        state.persisted = Some(mode);
    }
    state.validated = true;
    state.attempts = 0;
    state.next = None;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_our_server() {
        let data = r#"usb_backend: LIBUSB
executable_absolute_path: "C:\\app\\platform-tools\\adb.exe""#;
        assert_eq!(
            parse_status(data, Path::new(r"C:\app\platform-tools\adb.exe")),
            Some(true)
        );
        assert_eq!(parse_status(data, Path::new(r"C:\other\adb.exe")), None);
        assert!(parse_status("", Path::new("adb.exe")).is_none());
    }
    #[test]
    fn detect_android_usb_only() {
        assert!(has_interface(br"USB\Class_ff&SubClass_42&Prot_01"));
        assert!(!has_interface(br"USB\Class_ff&SubClass_42&Prot_02"));
        assert!(!has_interface(b"USB Composite Device"));
    }
    #[test]
    fn retry_cooldown_and_last_good() {
        let now = Instant::now();
        let mut r = Recovery::default();
        assert!(!r.ready(now));
        assert!(r.ready(now));
        assert!(r.retry(now, false));
        assert!(!r.ready(now));
        assert!(!r.ready(now + Duration::from_secs(9)));
        assert!(r.ready(now + Duration::from_secs(11)));
        assert!(!r.retry(now + Duration::from_secs(11), true));
        let mut known = Recovery {
            persisted: Some(true),
            validated: true,
            ..Default::default()
        };
        assert!(known.retry(now, true));
        assert!(!known.retry(now, true));
    }
}
