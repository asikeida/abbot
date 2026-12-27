#![cfg_attr(windows, windows_subsystem = "windows")]
mod ai;
mod device;
#[cfg(windows)]
mod usb;
mod incident;
mod vision;
use base64::{engine::general_purpose::STANDARD, Engine};
use device::{adb, package, shot};
use image::{
    imageops::{crop_imm, resize, FilterType::Triangle},
    GenericImageView, GrayImage,
};
use serde_json::{json, Value};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Instant,
};
use tauri::Manager;
use vision::{change, Hit};
static EPOCH: AtomicU64 = AtomicU64::new(0);
const MUSIC: &str = "com.luna.music";
static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
struct Frame {
    id: String,
    pkg: String,
    image: GrayImage,
    hit: Hit,
    ai: bool,
    candidate: Option<PathBuf>,
    at: Instant,
}
static LAST: Mutex<Option<Frame>> = Mutex::new(None);
fn jpeg(img: &image::DynamicImage) -> String {
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85)
        .encode_image(img)
        .expect("valid RGB or grayscale preview");
    format!("data:image/jpeg;base64,{}", STANDARD.encode(buf))
}
fn preview(img: &image::DynamicImage) -> String {
    let scaled = img.resize_exact(540, 540 * img.height() / img.width(), Triangle);
    jpeg(&image::DynamicImage::ImageRgb8(scaled.into_rgb8()))
}
fn folder(app: &tauri::AppHandle, id: &str, pkg: &str) -> Result<PathBuf, String> {
    let mut h = DefaultHasher::new();
    (id, pkg).hash(&mut h);
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join(format!("{:x}", h.finish())))
}
fn files(dir: &PathBuf) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .take(32)
        .collect()
}
#[tauri::command]
fn reset() -> u64 {
    ACTIVE.store(false, Ordering::SeqCst);
    *LAST.lock().unwrap() = None;
    let previous=EPOCH.fetch_add(1, Ordering::SeqCst);
    incident::clear(previous);
    previous+1
}
fn check(epoch: u64) -> Result<(), String> {
    if epoch != EPOCH.load(Ordering::SeqCst) {
        Err("已停止".into())
    } else {
        Ok(())
    }
}
#[tauri::command]
async fn run(
    app: tauri::AppHandle,
    op: String,
    id: String,
    pkg: String,
    epoch: u64,
    cloud: bool,
    name: String,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        check(epoch)?;
        if op=="save_failure"{
            let root=app.path().app_local_data_dir().map_err(|e|e.to_string())?.join("failures");
            return Ok(json!(incident::save(&root,epoch,&name)?));
        }
        if op == "connection" {return Ok(json!(device::list_devices()?));}
        if op == "devices" {
            #[cfg(windows)]
            let (rows,hint)=usb::discover(&app.path().app_local_data_dir().map_err(|e|e.to_string())?,epoch)?;
            #[cfg(not(windows))]
            let (rows,hint)=(device::list_devices()?,"");
            return Ok(json!({"rows":rows,"hint":hint}));
        }
        if id.is_empty() {
            return Err("请选择设备".into());
        }
        if op == "preview" {
            let img=device::capture(&id)?;
            #[cfg(windows)]
            if let Ok(dir)=app.path().app_local_data_dir(){usb::remember(&dir,epoch);}
            let (w,h)=img.dimensions();
            return Ok(json!({"src":preview(&img),"w":w,"h":h}));
        }
        if pkg != MUSIC {
            return Err("仅支持汽水音乐".into());
        }
        if op=="launch" {
            ACTIVE.store(true,Ordering::SeqCst);
            check(epoch)?;
            if package(&id).as_deref()!=Ok(MUSIC) {
                check(epoch)?;
                let out=adb(&id,&["shell","am","start","-a","android.intent.action.MAIN","-c","android.intent.category.LAUNCHER","-p",MUSIC])?;
                if String::from_utf8_lossy(&out).contains("Error") {
                    return Err("无法启动汽水音乐，请检查是否已安装".into());
                }
                for _ in 0..12 {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    check(epoch)?;
                    if package(&id).as_deref()==Ok(MUSIC){return Ok(json!(true))}
                }
                return Err("未能打开汽水音乐，请解锁手机并检查应用".into());
            }
            return Ok(json!(true));
        }
        let dir = folder(&app, &id, &pkg)?;
        if op == "library" || op == "clear" {
            if op=="clear" {for p in files(&dir){std::fs::remove_file(p).map_err(|e|e.to_string())?;}}
            return Ok(json!(files(&dir).len()));
        }
        let (foreground,live)=device::focus(&id)?;
        if foreground != pkg {
            return Err("前台应用变化，已暂停".into());
        }
        let screen = device::capture(&id)?;
        let img = screen.to_luma8();
        let (w, h) = img.dimensions();
        if op == "tap" {
            let f = LAST.lock().unwrap().take().ok_or("无可用目标")?;
            if f.id != id
                || f.pkg != pkg
                || f.at.elapsed().as_secs() > 30
                || img.dimensions() != f.image.dimensions()
            {
                return Err("目标过期".into());
            }
            let [x, y, a, b] = f.hit.rect;
            let part = |i: &GrayImage| crop_imm(i, x, y, a, b).to_image();
            if !vision::verify(&img,&f.image,&f.hit){
                return Ok(json!("页面变化或仍在等待，取消点击"));
            }
            if live != (f.hit.action=="live_exit") || device::focus(&id)? != (pkg.clone(),live) {
                return Err("前台应用变化".into());
            }
            check(epoch)?;
            adb(
                &id,
                &[
                    "shell",
                    "input",
                    "tap",
                    &(x + a / 2).to_string(),
                    &(y + b / 2).to_string(),
                ],
            )?;
            // A successful ADB command counts even when subsequent verification fails.
            let counted=f.hit.action=="reward";
            let outcome=(||->Result<Value,String>{
            for (i,delay) in [1500,1200,1600].into_iter().enumerate() {
                std::thread::sleep(std::time::Duration::from_millis(delay));
                check(epoch)?;
                let after=shot(&id)?;
                let (after_pkg,still_live)=device::focus(&id)?;
                check(epoch)?;
                if after.dimensions()!=img.dimensions() || after_pkg!=pkg {
                    return Err("前台应用或屏幕尺寸已改变，已暂停".into());
                }
                if live && !still_live {return Ok(json!("已退出直播间"))}
                if f.hit.action=="home" {return Ok(json!("已点击免费听，等待页面加载"))}
                if !live && (vision::success_dismissed(&img,&after,&f.hit) || change(&part(&img), &part(&after))>=0.18) {break}
                if i==2 {
                    incident::failed(epoch,&img,&after,&f.hit);
                    if live{return Err("直播间仍未退出，请检查手机画面".into())}
                    return Ok(json!("点击效果未确认"));
                }
            }
            let mut message = String::from("已点击，目标区域已变化");
            if let Some(p)=f.candidate.filter(|_|cloud) {
                let n=p.file_name().unwrap().to_string_lossy();
                let next=n.replace("2-pending-","").replace("1-pending-","2-pending-");
                std::fs::rename(&p,dir.join(next)).map_err(|e|e.to_string())?;
                message.push_str(if n.starts_with("2-") {"，模板已启用"} else {"，模板已确认 2/3"});
            }
            if f.ai && cloud && files(&dir).len() < 32 {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let t = resize(
                    &part(&img),
                    (a * 1080 / w).max(1),
                    (b * 1080 / w).max(1),
                    Triangle,
                );
                let mut hash = DefaultHasher::new();
                t.as_raw().hash(&mut hash);
                t.save(dir.join(format!("1-pending-{}-{:x}.png", f.hit.action, hash.finish())))
                    .map_err(|e| e.to_string())?;
                message.push_str("，已保存候选模板 1/3");
            } else if f.ai && cloud {
                message.push_str("，模板库已满，未保存");
            }
            Ok(json!(message))
            })();
            return Ok(match outcome {
                Ok(message)=>{
                    if message!="点击效果未确认"{incident::clear(epoch);}
                    json!({"message":message,"counted":counted})
                },
                Err(error)=>json!({"error":error,"counted":counted}),
            });
        }
        let src = preview(&screen);
        if let Some(wait)=vision::blocked(&img){
            check(epoch)?;
            *LAST.lock().unwrap()=None;
            return Ok(json!({"src":src,"w":w,"h":h,"wait":wait}));
        }
        let review = op == "review";
        let local = if live {vision::live_exit(&img)} else { vision::locate(&img, &vision::builtin()).or_else(||vision::home(&img)) };
        if live && local.is_none(){
            check(epoch)?;
            *LAST.lock().unwrap()=None;
            return Ok(json!({"src":src,"w":w,"h":h,"wait":"live"}));
        }
        let mut hit = local.and_then(|label| {
            if label.action == "claim" { vision::adjacent_close(&img, &label) } else { Some(label) }
        });
        let mut learned_close=false;
        let mut candidate=None;
        if !review && hit.is_none(){
            for p in files(&dir) {
                let n=p.file_name().unwrap().to_string_lossy();
                if let Ok(t)=image::open(&p){
                    let action=if n.contains("reward-"){"reward"}else if n.contains("close-"){"learned_close"}else{"claim"};
                    if let Some(mut found)=vision::locate(&img,&[(action,t.into_luma8())]){
                        if found.score<0.92{continue}
                        if action=="claim" {
                            let Some(cross)=vision::adjacent_close(&img,&found) else {continue};
                            found=cross;
                        } else if action=="learned_close" {
                            found.action="close".into();
                            // A bare X occurs in unrelated dialogs as well.
                            learned_close=true;
                        }
                        hit=Some(found);
                        if n.contains("pending-"){candidate=Some(p.clone())}
                        break
                    }
                }
            }
        }
        let mut used = false;
        let mut agreed=false;
        let current=if review && !live {hit.take()}else{None};
        let mut hash = DefaultHasher::new();
        resize(&img, 10, 15, Triangle)
            .iter()
            .for_each(|v| (v / 32).hash(&mut hash));
        let code = hash.finish().to_string();
        if hit.is_none() && cloud && (review || code != name) {
            check(epoch)?;
            if package(&id)?!=pkg{return Err("前台应用已变化".into())}
            used = true;
            let gray=jpeg(&image::DynamicImage::ImageLuma8(resize(&img,540,540*h/w,Triangle)));
            incident::reviewed(epoch,&img,None);
            hit = ai::request(Some(&gray))?.and_then(|mut v| {
                let [x, y, a, b] = v.rect;
                v.rect = [x * w / 1000, y * h / 1000, a * w / 1000, b * h / 1000];
                if v.action=="claim" { vision::adjacent_close(&img,&v) } else { Some(v) }
            });
        }
        check(epoch)?;
        if used {
            incident::reviewed(epoch,&img,hit.as_ref());
            if let (Some(local),Some(suggestion))=(current,hit.as_ref()){
                if matches!(local.action.as_str(),"close"|"reward") && incident::agrees(epoch,&local,suggestion){
                    agreed=true;
                    hit=Some(local);
                }
            }
        }
        let result = json!({"src":src,"w":w,"h":h,"hit":hit,"used":used,"agreed":agreed,"confirm":(used&&!agreed)||candidate.is_some()||learned_close,"code":code});
        *LAST.lock().unwrap() = hit.map(|hit| Frame {
            id,
            pkg,
            image: img,
            hit,
            ai: used && !agreed,
            candidate,
            at: Instant::now(),
        });
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn pause_alert(window: tauri::WebviewWindow, message: String) -> Result<(), String> {
    let _ = window.unminimize();
    let _ = window.set_focus();
    #[cfg(windows)]
    {
        let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
        tauri::async_runtime::spawn_blocking(move || {
            #[link(name = "user32")]
            extern "system" {
                fn MessageBoxW(
                    owner: isize,
                    text: *const u16,
                    title: *const u16,
                    flags: u32,
                ) -> i32;
            }
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            let text = wide(&message);
            let title = wide("汽水畅行助手 · 任务已暂停");
            // MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST. The owner stays
            // disabled until dismissal. Both UTF-16 buffers live through the call.
            let result = unsafe {
                MessageBoxW(
                    owner,
                    text.as_ptr(),
                    title.as_ptr(),
                    0x30 | 0x10000 | 0x40000,
                )
            };
            if result == 0 {
                Err("无法显示系统提示".to_string())
            } else {
                Ok(())
            }
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        Err(message)
    }
}
#[tauri::command]
async fn window_action(window: tauri::WebviewWindow, action: String) -> Result<(), String> {
    match action.as_str() {
        "min" => window.minimize(),
        "max" => {
            if window.is_maximized().unwrap_or(false) {
                window.unmaximize()
            } else {
                window.maximize()
            }
        }
        "drag" => window.start_dragging(),
        "close" => window.close(),
        _ => return Err("未知窗口操作".into()),
    }
    .map_err(|e| e.to_string())
}
fn main() {
    tauri::Builder::default()
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if ACTIVE.load(Ordering::SeqCst) {
                    api.prevent_close();
                    if let Some(view) = window.get_webview_window("main") {
                        let _ = view.eval("window.dispatchEvent(new Event('abbot-close'))");
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            run,
            reset,
            pause_alert,
            window_action,
            ai::credential
        ])
        .run(tauri::generate_context!())
        .expect("汽水畅行助手启动失败")
}
