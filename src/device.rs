use image::GrayImage;
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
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
pub fn shot(id: &str) -> Result<GrayImage, String> {
    if id.is_empty() {
        return Err("请先选择手机".into());
    }
    let data = adb(id, &["exec-out", "screencap", "-p"])?;
    let pic = image::load_from_memory(&data)
        .map_err(|_| "截图解码失败")?
        .into_luma8();
    if pic.width() >= pic.height() {
        return Err("请恢复竖屏".into());
    }
    Ok(pic)
}
pub fn package(id: &str) -> Result<String, String> {
    let data = adb(id, &["shell", "dumpsys", "window"])?;
    let text = String::from_utf8_lossy(&data);
    text.lines()
        .filter(|l| l.contains("mCurrentFocus="))
        .flat_map(|l| l.split_whitespace())
        .find_map(|v| v.split_once('/').map(|p| p.0.to_string()))
        .filter(|s| s.contains('.'))
        .ok_or("未识别前台应用，请打开任务页面".into())
}
