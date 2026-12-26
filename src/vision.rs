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
            let u = s.as_raw()[((y + j) * s.width() + x + i) as usize] as f32;
            let v = t.as_raw()[(j * t.width() + i) as usize] as f32;
            a += u;
            b += v;
            aa += u * u;
            bb += v * v;
            ab += u * v;
            n += 1.;
        }
    }
    let d = (n * aa - a * a) * (n * bb - b * b);
    if d <= 1. {
        0.
    } else {
        (n * ab - a * b) / d.sqrt()
    }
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
            "reward" => (0, h / 3, h * 82 / 100),
            "loading" => (100, h * 46 / 100, h * 58 / 100),
            "empty" => (50, h * 38 / 100, h * 62 / 100),
            _ => (185, 0, h * 15 / 100),
        };
        let mut best = None;
        let mut max = if matches!(*action, "loading" | "countdown") {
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
                for x in l..=360 - w {
                    if corr(&im, &small, x, y, (w / 14).clamp(3, 6) as usize) < 0.65 {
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
