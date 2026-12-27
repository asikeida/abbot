use image::{
    imageops::{resize, FilterType::Triangle},
    GrayImage,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Hit {
    pub action: String,
    pub rect: [u32; 4],
    pub score: f32,
}
pub fn builtin() -> Vec<(&'static str, GrayImage)> {
    macro_rules! tpl {
        ($a:literal,$n:literal) => {
            (
                $a,
                image::load_from_memory(include_bytes!(concat!("../templates/", $n, ".png")))
                    .unwrap()
                    .into_luma8(),
            )
        };
    }
    vec![
        tpl!("reward", "reward_green"),
        tpl!("reward", "reward_green_and"),
        tpl!("reward", "reward_red"),
        tpl!("empty", "novideo_text"),
        tpl!("claim", "claimed_success"),
        tpl!("close", "novideo_close"),
    ]
}
// Normalized correlation on a sparse grid, followed by dense confirmation.
fn corr(s: &GrayImage, t: &GrayImage, x: u32, y: u32, step: usize) -> f32 {
    let (mut a, mut b, mut aa, mut bb, mut ab, mut n) = (0., 0., 0., 0., 0., 0.);
    for j in (1..t.height() - 1).step_by(step) {
        for i in (1..t.width() - 1).step_by(step) {
            let u = s.as_raw()[((y + j) * s.width() + x + i) as usize] as f64;
            let v = t.as_raw()[(j * t.width() + i) as usize] as f64;
            a += u;
            b += v;
            aa += u * u;
            bb += v * v;
            ab += u * v;
            n += 1.;
        }
    }
    let (u, v) = (n * aa - a * a, n * bb - b * b);
    // Require at least four gray levels of standard deviation in both patches.
    if n < 4. || u < 16. * n * n || v < 16. * n * n {
        return 0.;
    }
    let score = (n * ab - a * b) / (u * v).sqrt();
    if score.is_finite() && score.abs() <= 1.000001 {
        score.clamp(-1., 1.) as f32
    } else {
        0.
    }
}

// The success label is an anchor, never a tap target. Search only immediately
// to its right, using the central glyph from the built-in close template.
pub fn adjacent_close(s: &GrayImage, label: &Hit) -> Option<Hit> {
    let [x, y, w, h] = label.rect;
    let glyph = image::imageops::crop_imm(&builtin()[5].1, 32, 28, 36, 36).to_image();
    let mut best = None;
    let mut score = 0.78;
    for k in [50, 60, 70, 80, 90, 100] {
        let size = h * k / 100;
        if size < 10 {
            continue;
        }
        let t = resize(&glyph, size, size, Triangle);
        for cy in (y + h / 5)..=(y + 4 * h / 5) {
            for cx in (x + w + size / 2)..=(x + w + h * 3 / 2).min(s.width()) {
                let (left, top) = (cx - size / 2, cy.saturating_sub(size / 2));
                if left + size > s.width() || top + size > s.height() {
                    continue;
                }
                let r = corr(s, &t, left, top, 2);
                if r > score {
                    score = r;
                    best = Some(Hit {
                        action: "close".into(),
                        rect: [left, top, size, size],
                        score: r.min(label.score),
                    });
                }
            }
        }
    }
    best
}

#[test]
fn pale_background_is_not_a_button() {
    let mut flat = GrayImage::from_pixel(1080, 2400, image::Luma([246]));
    for (i, pixel) in flat.iter_mut().enumerate() {
        *pixel += (i % 3) as u8;
    }
    assert!(locate(&flat, &builtin()).is_none());
}

#[test]
fn requires_cross_beside_label() {
    let mut s = GrayImage::new(1080, 2400);
    let ts = builtin();
    image::imageops::replace(&mut s, &ts[4].1, 789, 129);
    let label = locate(&s, &ts).unwrap();
    assert!(adjacent_close(&s, &label).is_none());
    image::imageops::replace(&mut s, &ts[5].1, 934, 109);
    let [x, y, w, h] = adjacent_close(&s, &label).unwrap().rect;
    assert!((x + w / 2).abs_diff(984) < 4 && (y + h / 2).abs_diff(155) < 4);
}
pub fn locate(s: &GrayImage, templates: &[(&str, GrayImage)]) -> Option<Hit> {
    let h = (s.height() * 360 / s.width()).max(1);
    let im = resize(s, 360, h, Triangle);
    let mut empty = false;
    let mut reward: Option<Hit> = None;
    for (action, t) in templates
        .iter()
        .filter(|t| t.0 == "reward")
        .chain(templates.iter().filter(|t| t.0 != "reward"))
    {
        if *action != "reward" && reward.is_some() {
            return reward;
        }
        if *action == "close" && !empty || *action == "claim" && empty {
            continue;
        }
        let (l, r, b) = match *action {
            "home" => (190, h * 68 / 100, h * 93 / 100),
            "live_exit" => (305, h * 4 / 100, h * 13 / 100),
            "discover" => (0, h * 87 / 100, h),
            "mode" => (0, 0, h / 6),
            "reward" => (0, h / 3, h * 82 / 100),
            "loading" => (100, h * 46 / 100, h * 58 / 100),
            "empty" => (50, h * 38 / 100, h * 62 / 100),
            _ => (185, 0, h * 15 / 100),
        };
        let mut best = None;
        let mut max = if matches!(*action, "loading" | "countdown" | "mode" | "discover") {
            0.70
        } else {
            0.82
        };
        for k in [100, 93, 107, 85, 115, 77, 123, 70, 130] {
            let w = (t.width() * k + 150) / 300;
            let th = (t.height() * k + 150) / 300;
            if w + l > 360 || th + r > b || w < 4 || th < 4 {
                continue;
            }
            let small = resize(t, w, th, Triangle);
            for y in r..=b - th {
                let right = match *action {
                    "discover" => 100,
                    "mode" => 205,
                    _ => 360,
                };
                if w > right {
                    continue;
                }
                for x in l..=right - w {
                    if !matches!(*action, "mode" | "discover" | "live_exit")
                        && corr(&im, &small, x, y, (w / 14).clamp(3, 6) as usize) < 0.65
                    {
                        continue;
                    }
                    let score = corr(&im, &small, x, y, 1);
                    if score > max {
                        max = score;
                        best = Some(Hit {
                            action: action.to_string(),
                            score,
                            rect: [x, y, w, th].map(|v| v * s.width() / 360),
                        });
                    }
                }
            }
            if max > 0.98 {
                break;
            }
        }
        if let Some(hit) = best {
            if *action == "reward" {
                if reward.as_ref().is_none_or(|r| r.score < hit.score) {
                    reward = Some(hit)
                }
                continue;
            }
            if *action == "empty" {
                empty = true;
                continue;
            }
            if *action == "close" && hit.rect[1] + hit.rect[3] / 2 > s.height() / 19 {
                continue;
            }
            return Some(hit);
        }
    }
    reward
}
fn home_templates() -> &'static [(&'static str, GrayImage); 3] {
    static HOME: std::sync::OnceLock<[(&str, GrayImage); 3]> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let read = |b: &[u8]| image::load_from_memory(b).unwrap().into_luma8();
        [
            ("home", read(include_bytes!("../templates/free_listen.png"))),
            (
                "discover",
                read(include_bytes!("../templates/home_discover.png")),
            ),
            ("mode", read(include_bytes!("../templates/home_mode.png"))),
        ]
    })
}
pub fn home(s: &GrayImage) -> Option<Hit> {
    let ts = home_templates();
    let button = locate(s, &ts[..1])?;
    locate(s, &ts[1..]).map(|_| button)
}
pub fn success(s: &GrayImage) -> Option<Hit> {
    locate(s, &builtin()[4..5])
}
pub fn live_exit(s: &GrayImage) -> Option<Hit> {
    let icon = image::load_from_memory(include_bytes!("../templates/live_exit.png"))
        .unwrap()
        .into_luma8();
    locate(s, &[("live_exit", icon)])
}
#[test]
#[ignore = "set ABBOT_LIVE to the live room screenshot"]
fn live_photo() {
    let s = image::open(std::env::var("ABBOT_LIVE").unwrap())
        .unwrap()
        .into_luma8();
    assert!(blocked(&s).is_none());
    let hit = live_exit(&s).unwrap();
    eprintln!("{hit:?}");
    let [x, y, w, h] = hit.rect;
    assert!((x + w / 2).abs_diff(1014) < 6 && (y + h / 2).abs_diff(192) < 6);
    assert!(verify(&s, &s, &hit));
}
#[test]
fn live_icon_requires_top_right() {
    let mut s = GrayImage::new(1080, 2400);
    let icon = image::load_from_memory(include_bytes!("../templates/live_exit.png"))
        .unwrap()
        .into_luma8();
    image::imageops::replace(&mut s, &icon, 200, 1100);
    assert!(live_exit(&s).is_none());
    image::imageops::replace(&mut s, &icon, 990, 168);
    assert_eq!(live_exit(&s).unwrap().action, "live_exit");
}
pub fn success_dismissed(before: &GrayImage, after: &GrayImage, target: &Hit) -> bool {
    if target.action != "close" || before.dimensions() != after.dimensions() {
        return false;
    }
    let Some(label) = success(before) else {
        return false;
    };
    let [x, y, w, h] = target.rect;
    let [l, t, a, b] = label.rect;
    let (cx, cy) = (x + w / 2, y + h / 2);
    cx >= l + a
        && cx <= l + a + 2 * b
        && cy >= t
        && cy <= t + b
        && success(after).is_none()
        && blocked(after).is_none()
}

#[test]
fn home_requires_navigation_and_ignores_days() {
    let ts = home_templates();
    let mut s = GrayImage::from_pixel(1080, 2400, image::Luma([123]));
    image::imageops::replace(&mut s, &ts[0].1, 758, 1980);
    assert!(home(&s).is_none());
    image::imageops::replace(&mut s, &ts[1].1, 56, 2252);
    for width in [720, 1080, 1200] {
        let sample = resize(&s, width, width * 2400 / 1080, Triangle);
        let hit = home(&sample).expect("home button");
        assert!((hit.rect[0] + hit.rect[2] / 2).abs_diff(width * 814 / 1080) < 10);
    }
}
#[test]
#[ignore = "set ABBOT_HOME to the original phone screenshot"]
fn home_photo() {
    let s = image::open(std::env::var("ABBOT_HOME").unwrap())
        .unwrap()
        .into_luma8();
    assert!(blocked(&s).is_none());
    let target = home(&s).unwrap();
    eprintln!("{target:?}");
    assert!(verify(&s, &s, &target));
    assert!((target.rect[1] + target.rect[3] / 2).abs_diff(2004) < 10);
}
pub fn change(a: &GrayImage, b: &GrayImage) -> f32 {
    if a.dimensions() != b.dimensions() {
        return 1.;
    }
    a.iter()
        .zip(b.iter())
        .filter(|(x, y)| x.abs_diff(**y) > 30)
        .count() as f32
        / a.len() as f32
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_and_blank() {
        let ts = builtin();
        for w in [720, 1080, 1440] {
            let mut s = GrayImage::new(w, w * 2);
            assert!(locate(&s, &ts).is_none());
            let t = resize(&ts[4].1, w * 150 / 1080, w * 48 / 1080, Triangle);
            image::imageops::replace(&mut s, &t, (w * 3 / 4) as i64, (w / 10) as i64);
            assert_eq!(locate(&s, &ts).unwrap().action, "claim");
        }
    }
}
#[test]
fn popup_precedes_claim_and_countdown_changes() {
    let ts = builtin();
    for n in 0..3 {
        let mut s = GrayImage::new(1080, 2400);
        image::imageops::replace(&mut s, &ts[4].1, 810, 120);
        image::imageops::replace(&mut s, &ts[n].1, 223, 1222);
        let hit = locate(&s, &ts).unwrap();
        assert_eq!(hit.action, "reward", "{n}");
        assert!(
            (hit.rect[0] as i32 + hit.rect[2] as i32 / 2 - 223 - ts[n].1.width() as i32 / 2).abs()
                < 10,
            "{n} {hit:?}"
        );
    }
    let mut a = GrayImage::new(200, 30);
    let b = a.clone();
    for i in 0..40 {
        a.put_pixel(i, 5, image::Luma([110]))
    }
    assert!(change(&a, &b) > 0.004);
}

pub fn blocked(s: &GrayImage) -> Option<String> {
    let guards = [
        (
            "loading",
            image::load_from_memory(include_bytes!("../templates/loading.png"))
                .unwrap()
                .into_luma8(),
        ),
        (
            "countdown",
            image::load_from_memory(include_bytes!("../templates/countdown.png"))
                .unwrap()
                .into_luma8(),
        ),
    ];
    locate(s, &guards).map(|h| h.action)
}
pub fn verify(s: &GrayImage, previous: &GrayImage, target: &Hit) -> bool {
    if s.dimensions() != previous.dimensions() || blocked(s).is_some() {
        return false;
    }
    let [x, y, w, h] = target.rect;
    if target.action == "home" && home(s).is_none() {
        return false;
    }
    if target.action == "live_exit" {
        // The video behind the icon changes continuously.
        return live_exit(s).is_some_and(|hit| {
            let [l, t, a, b] = hit.rect;
            (x + w / 2).abs_diff(l + a / 2) <= w / 5 && (y + h / 2).abs_diff(t + b / 2) <= h / 5
        });
    }
    let part = |i: &GrayImage| image::imageops::crop_imm(i, x, y, w, h).to_image();
    if change(&part(s), &part(previous)) > 0.035 {
        return false;
    }
    if target.action == "claim" {
        let l = x.saturating_sub(w * 3 / 2);
        let band = |i: &GrayImage| image::imageops::crop_imm(i, l, y, x - l, h).to_image();
        if change(&band(s), &band(previous)) > 0.004
            || part(s).iter().filter(|v| **v > 145).count() < (w * h / 100) as usize
        {
            return false;
        }
    }
    true
}
#[test]
fn overlay_and_countdown_block_background_claim() {
    let ts = builtin();
    for (name, data, x, y) in [
        (
            "loading",
            include_bytes!("../templates/loading.png").as_slice(),
            420,
            1252,
        ),
        (
            "countdown",
            include_bytes!("../templates/countdown.png").as_slice(),
            756,
            137,
        ),
    ] {
        let mut s = GrayImage::new(1080, 2400);
        image::imageops::replace(&mut s, &ts[4].1, 789, 129);
        let hit = Hit {
            action: "claim".into(),
            rect: [789, 129, 150, 48],
            score: 1.,
        };
        assert!(verify(&s, &s, &hit));
        let mut overlay = s.clone();
        image::imageops::replace(
            &mut overlay,
            &image::load_from_memory(data).unwrap().into_luma8(),
            x,
            y,
        );
        assert_eq!(blocked(&overlay).as_deref(), Some(name));
        assert!(!verify(&overlay, &s, &hit));
    }
}

#[test]
#[ignore = "set ABBOT_PREVIEW to the 455x980 screenshot with a marked false positive"]
fn preview_sample() {
    let raw = image::open(std::env::var("ABBOT_PREVIEW").unwrap())
        .unwrap()
        .into_luma8();
    let img = resize(
        &image::imageops::crop_imm(&raw, 8, 0, 438, 974).to_image(),
        1080,
        2400,
        Triangle,
    );
    assert!(blocked(&img).is_none());
    let label = locate(&img, &builtin()).unwrap();
    eprintln!("{label:?}");
    let hit = adjacent_close(&img, &label).unwrap();
    assert!(!success_dismissed(&img, &img, &hit));
    let blank = GrayImage::new(1080, 2400);
    assert!(success_dismissed(&img, &blank, &hit));
    assert!(!success_dismissed(&blank, &img, &hit));
    eprintln!("{hit:?}");
    let [x, y, w, h] = hit.rect;
    assert!((x + w / 2).abs_diff(981) < 10 && (y + h / 2).abs_diff(140) < 10);
}
