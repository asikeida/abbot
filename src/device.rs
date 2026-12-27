use image::GrayImage;
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
static LIBUSB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn list_with_retry(
    switch: bool,
    mut list: impl FnMut() -> Result<Vec<String>, String>,
    restart: impl FnOnce() -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let rows = list()?;
    // Unauthorized and offline devices also belong to the shared server.
    if !switch || !rows.is_empty() {
        return Ok(rows);
    }
    restart()?;
    list()
}

pub fn devices(switch: bool) -> Result<Vec<String>, String> {
    list_with_retry(
        switch,
        || {
            Ok(String::from_utf8_lossy(&adb("", &["devices", "-l"])?)
                .lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .map(str::to_owned)
                .collect())
        },
        switch_backend,
    )
}

#[cfg(windows)]
fn switch_backend() -> Result<(), String> {
    use std::sync::atomic::Ordering;
    if [
        "ADB_SERVER_SOCKET",
        "ANDROID_ADB_SERVER_ADDRESS",
        "ANDROID_ADB_SERVER_PORT",
        "ADB_LIBUSB",
    ]
    .iter()
    .any(|k| std::env::var_os(k).is_some())
    {
        return Err("检测到自定义 ADB 配置，未重启服务".into());
    }
    let status = adb("", &["server-status"])?;
    let use_libusb = match String::from_utf8_lossy(&status)
        .lines()
        .find_map(|s| s.strip_prefix("usb_backend: "))
    {
        Some("LIBADBUSB") => true,
        Some("LIBUSB") => false,
        _ => return Err("无法识别 ADB USB 后端，未重启服务".into()),
    };
    adb("", &["kill-server"])?;
    LIBUSB.store(use_libusb, Ordering::SeqCst);
    adb("", &["start-server"])?;
    Ok(())
}

#[cfg(not(windows))]
fn switch_backend() -> Result<(), String> {
    Err("仅 Windows 支持切换 USB 后端".into())
}

pub fn adb(id: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let bin = std::env::current_exe()
        .unwrap()
        .with_file_name("platform-tools")
        .join(if cfg!(windows) { "adb.exe" } else { "adb" });
    let mut cmd = Command::new(if bin.is_file() { bin } else { "adb".into() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        if std::env::var_os("ADB_LIBUSB").is_none() {
            let enabled = LIBUSB.load(std::sync::atomic::Ordering::SeqCst);
            cmd.env("ADB_LIBUSB", if enabled { "1" } else { "0" });
        }
    }
    if !id.is_empty() {
        cmd.args(["-s", id]);
    }
    let mut child = cmd
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "无法启动 ADB，请检查安装")?;
    let pipe = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut v = vec![];
        pipe.take(40_000_000).read_to_end(&mut v).map(|_| v)
    });
    let start = Instant::now();
    loop {
        if let Ok(Some(code)) = child.try_wait() {
            if !code.success() {
                return Err("ADB 操作失败，请检查授权和连接".into());
            }
            return reader.join().unwrap().map_err(|e| e.to_string());
        }
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("ADB 超时".into());
        }
        thread::sleep(Duration::from_millis(30))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an authorized Android device and adb on PATH"]
    fn connected_phone() {
        let rows = devices(false).unwrap();
        assert!(rows
            .iter()
            .any(|row| row.split_whitespace().nth(1) == Some("device")));
    }

    #[test]
    fn preserve_existing_connections() {
        for state in ["device", "offline", "unauthorized"] {
            let rows = list_with_retry(true, || Ok(vec![state.into()]), || panic!()).unwrap();
            assert_eq!(rows, [state]);
        }
        assert!(list_with_retry(false, || Ok(vec![]), || panic!())
            .unwrap()
            .is_empty());
        assert!(list_with_retry(true, || Err("timeout".into()), || panic!()).is_err());
    }

    #[test]
    fn retry_once_when_empty() {
        let mut replies = [vec![], vec!["serial device".into()]].into_iter();
        let mut restarted = false;
        let rows = list_with_retry(
            true,
            || Ok(replies.next().unwrap()),
            || {
                restarted = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(restarted);
        assert_eq!(rows, ["serial device"]);
    }
}
pub fn shot(id: &str) -> Result<GrayImage, String> {
    Ok(capture(id)?.into_luma8())
}
pub fn capture(id: &str) -> Result<image::DynamicImage, String> {
    if id.is_empty() {
        return Err("请先选择手机".into());
    }
    let data = adb(id, &["exec-out", "screencap", "-p"])?;
    let pic = image::load_from_memory(&data).map_err(|_| "截图解码失败")?;
    if pic.width() >= pic.height() {
        return Err("请恢复竖屏".into());
    }
    Ok(pic)
}
pub fn package(id: &str) -> Result<String, String> {
    focus(id).map(|(pkg, _)| pkg)
}
pub fn focus(id: &str) -> Result<(String, bool), String> {
    let data = adb(id, &["shell", "dumpsys", "window"])?;
    let text = String::from_utf8_lossy(&data);
    text.lines()
        .filter(|l| l.contains("mCurrentFocus="))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|v| v.split_once('/'))
        .find(|(pkg, _)| pkg.contains('.'))
        .map(|(pkg, activity)| {
            (
                pkg.to_owned(),
                activity
                    .trim_end_matches('}')
                    .ends_with(".LunaDefaultLivePlayerActivity"),
            )
        })
        .ok_or("未识别前台应用，请打开任务页面".into())
}
