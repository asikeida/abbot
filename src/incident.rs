use crate::vision::Hit;
use image::GrayImage;
use std::{
    fs, io,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

// Keep only the current unsuccessful sequence in memory. No image is persisted
// on recovery, normal completion, or manual stop.
static PENDING: Mutex<Option<Incident>> = Mutex::new(None);
struct Incident {
    epoch: u64,
    before: GrayImage,
    after: GrayImage,
    target: Hit,
    review: Option<GrayImage>,
    suggestion: Option<Hit>,
}

pub fn failed(epoch: u64, before: &GrayImage, after: &GrayImage, target: &Hit) {
    let mut state = PENDING.lock().unwrap();
    let review = state
        .as_ref()
        .filter(|s| s.epoch == epoch)
        .and_then(|s| s.review.clone());
    let suggestion = state
        .as_ref()
        .filter(|s| s.epoch == epoch)
        .and_then(|s| s.suggestion.clone());
    *state = Some(Incident {
        epoch,
        before: before.clone(),
        after: after.clone(),
        target: target.clone(),
        review,
        suggestion,
    });
}
pub fn reviewed(epoch: u64, img: &GrayImage, hit: Option<&Hit>) {
    if let Some(s) = PENDING
        .lock()
        .unwrap()
        .as_mut()
        .filter(|s| s.epoch == epoch)
    {
        s.review = Some(img.clone());
        s.suggestion = hit.cloned();
    }
}
pub fn clear(epoch: u64) {
    let mut state = PENDING.lock().unwrap();
    if state.as_ref().is_some_and(|s| s.epoch == epoch) {
        *state = None
    }
}
pub fn same(a: &Hit, b: &Hit) -> bool {
    let [x, y, w, h] = a.rect;
    let [u, v, p, q] = b.rect;
    a.action == b.action
        && (x + w / 2).abs_diff(u + p / 2) <= w.min(p) / 3
        && (y + h / 2).abs_diff(v + q / 2) <= h.min(q) / 3
}
pub fn agrees(epoch: u64, local: &Hit, ai: &Hit) -> bool {
    same(local, ai)
        && PENDING
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|s| s.epoch == epoch && same(&s.target, local))
}
pub fn save(root: &Path, epoch: u64, reason: &str) -> Result<Option<String>, String> {
    let mut state = PENDING.lock().unwrap();
    if state.as_ref().is_none_or(|s| s.epoch != epoch) {
        return Ok(None);
    }
    let s = state.take().unwrap();
    drop(state);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let dir = root.join(format!("failure-{stamp:020}"));
    fs::create_dir_all(root)
        .and_then(|_| fs::create_dir(&dir))
        .map_err(|e| e.to_string())?;
    let meta = serde_json::json!({"reason":reason,"target":s.target,"ai":s.suggestion,"timestamp_ms":stamp as u64});
    fs::write(dir.join("report.json"), meta.to_string()).map_err(|e| e.to_string())?;
    prune(root).map_err(|e| e.to_string())?;
    for (name, img) in [
        ("before.png", Some(s.before)),
        ("after.png", Some(s.after)),
        ("review.png", s.review),
    ] {
        if let Some(img) = img {
            img.save(dir.join(name)).map_err(|e| e.to_string())?
        }
    }
    Ok(Some(dir.display().to_string()))
}
fn prune(root: &Path) -> io::Result<()> {
    let mut dirs = Vec::new();
    for item in fs::read_dir(root)? {
        let item = item?;
        let name = item.file_name();
        if item.file_type()?.is_dir()
            && name
                .to_string_lossy()
                .strip_prefix("failure-")
                .is_some_and(|s| s.len() == 20 && s.bytes().all(|x| x.is_ascii_digit()))
            && item.path().join("report.json").is_file()
        {
            dirs.push(item.path());
        }
    }
    dirs.sort();
    for dir in dirs.iter().rev().skip(10) {
        for name in ["before.png", "after.png", "review.png", "report.json"] {
            let p = dir.join(name);
            if p.is_file() {
                fs::remove_file(p)?
            }
        }
        if fs::read_dir(dir)?.next().is_none() {
            fs::remove_dir(dir)?
        }
    }
    Ok(())
}
#[test]
fn matching_requires_action_and_center() {
    let a = Hit {
        action: "close".into(),
        rect: [100, 100, 30, 30],
        score: 0.94,
    };
    let mut b = a.clone();
    b.rect[0] += 4;
    assert!(same(&a, &b));
    b.rect[0] += 15;
    assert!(!same(&a, &b));
    b.rect = a.rect;
    b.action = "reward".into();
    assert!(!same(&a, &b));
}
#[test]
fn retains_ten_incidents_only() {
    let root = std::env::temp_dir().join(format!(
        "qishui-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let img = GrayImage::new(40, 40);
    let hit = Hit {
        action: "close".into(),
        rect: [1, 2, 10, 10],
        score: 0.9,
    };
    failed(1, &img, &img, &hit);
    clear(1);
    assert!(save(&root, 1, "stop").unwrap().is_none());
    assert!(!root.exists());
    for n in 0..11 {
        failed(2, &img, &img, &hit);
        reviewed(2, &img, Some(&hit));
        let dir = save(&root, 2, "test").unwrap().unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        std::thread::sleep(std::time::Duration::from_millis(4));
        if n == 0 {
            fs::write(root.join("unrelated"), "keep").unwrap()
        }
    }
    assert_eq!(fs::read_dir(&root).unwrap().count(), 11);
    assert!(root.join("unrelated").is_file());
    assert!(
        root.starts_with(std::env::temp_dir())
            && root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("qishui-test-")
    );
    fs::remove_dir_all(root).unwrap();
}
