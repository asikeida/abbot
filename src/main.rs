#![cfg_attr(windows, windows_subsystem = "windows")]
mod ai;
mod device;
mod vision;
use base64::{engine::general_purpose::STANDARD, Engine};
use device::{adb, package, shot};
use image::{
    imageops::{crop_imm, resize, FilterType::Triangle},
    GrayImage,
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
fn jpeg(img: &GrayImage) -> String {
    let mut buf = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85)
        .encode_image(img)
        .unwrap();
    format!("data:image/jpeg;base64,{}", STANDARD.encode(buf))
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
    EPOCH.fetch_add(1, Ordering::SeqCst) + 1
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
        if op == "devices" || op == "switch_usb" {
            return Ok(json!(device::devices(op == "switch_usb")?));
        }
        if id.is_empty() {
            return Err("请选择设备".into());
        }
        if op == "bind" {
            return Ok(json!(package(&id)?));
        }
        if pkg.is_empty() {
            return Err("请先绑定当前应用".into());
        }
        let dir = folder(&app, &id, &pkg)?;
        if op == "library" || op == "delete" {
            let mut list = vec![];
            for p in files(&dir) {
                let n = p.file_name().unwrap().to_string_lossy().into_owned();
                if op == "delete" && n == name {
                    std::fs::remove_file(p).map_err(|e| e.to_string())?;
                    continue;
                }
                if let Ok(t) = image::open(p) {
                    list.push(json!({"name":n,"src":jpeg(&t.into_luma8())}))
                }
            }
            return Ok(json!(list));
        }
        if package(&id)? != pkg {
            return Err("前台应用变化，已暂停".into());
        }
        let img = shot(&id)?;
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
            if package(&id)? != pkg {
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
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let after = shot(&id)?;
            check(epoch)?;
            if after.dimensions() != img.dimensions() || package(&id)? != pkg {
                return Err("前台应用或屏幕尺寸已改变，已暂停".into());
            }
            if change(&part(&img), &part(&after)) < 0.18 {
                return Ok(json!("点击效果未确认"));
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
            return Ok(json!(message));
        }
        let preview = resize(&img, 540, 540 * h / w, Triangle);
        let src = jpeg(&preview);
        if let Some(wait)=vision::blocked(&img){
            check(epoch)?;
            *LAST.lock().unwrap()=None;
            return Ok(json!({"src":src,"w":w,"h":h,"wait":wait}));
        }
        let review = op == "review";
        let local = if review { None } else { vision::locate(&img, &vision::builtin()) };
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
        let mut hash = DefaultHasher::new();
        resize(&img, 10, 15, Triangle)
            .iter()
            .for_each(|v| (v / 32).hash(&mut hash));
        let code = hash.finish().to_string();
        if hit.is_none() && cloud && (review || code != name) {
            check(epoch)?;
            if package(&id)?!=pkg{return Err("前台应用已变化".into())}
            used = true;
            hit = ai::request(Some(&src))?.and_then(|mut v| {
                let [x, y, a, b] = v.rect;
                v.rect = [x * w / 1000, y * h / 1000, a * w / 1000, b * h / 1000];
                if v.action=="claim" { vision::adjacent_close(&img,&v) } else { Some(v) }
            });
        }
        check(epoch)?;
        let result = json!({"src":src,"w":w,"h":h,"hit":hit,"used":used,"confirm":used||candidate.is_some()||learned_close,"code":code});
        *LAST.lock().unwrap() = hit.map(|hit| Frame {
            id,
            pkg,
            image: img,
            hit,
            ai: used,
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
                fn MessageBoxW(owner: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
            }
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            let text = wide(&message);
            let title = wide("abbot · 任务已暂停");
            // MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST. The owner stays
            // disabled until dismissal. Both UTF-16 buffers live through the call.
            let result = unsafe {
                MessageBoxW(owner, text.as_ptr(), title.as_ptr(), 0x30 | 0x10000 | 0x40000)
            };
            if result == 0 { Err("无法显示系统提示".to_string()) } else { Ok(()) }
        }).await.map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        Err(message)
    }
}
fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![run, reset, pause_alert, ai::credential])
        .run(tauri::generate_context!())
        .expect("Abbot 启动失败")
}
