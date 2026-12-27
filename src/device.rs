use image::GrayImage;
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[cfg(windows)]
pub(crate) static LIBUSB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn list_devices() -> Result<Vec<String>, String> {
    let bytes = adb("", &["devices", "-l"])?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    if !lines
        .next()
        .is_some_and(|s| s.trim() == "List of devices attached")
    {
        return Err("ADB 返回的设备列表无效".into());
    }
    Ok(lines
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect())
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
    cmd.args(args);
    run_command(cmd, Duration::from_secs(10))
}
pub(crate) fn run_command(mut cmd: Command, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut child = cmd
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
        if start.elapsed() > timeout {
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
        let rows = list_devices().unwrap();
        assert!(rows
            .iter()
            .any(|row| row.split_whitespace().nth(1) == Some("device")));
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
