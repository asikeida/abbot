use crate::vision::Hit;
use serde_json::{json, Value};
fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new("app.abbot.desktop", "deepseek").map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn credential(op: String, key: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let e = entry()?;
        match op.as_str() {
            "save" if key.trim().len() > 10 => e
                .set_password(key.trim())
                .map(|_| true)
                .map_err(|_| "系统密钥库不可用或已锁定".into()),
            "clear" => e
                .delete_credential()
                .map(|_| false)
                .map_err(|e| e.to_string()),
            "status" => match e.get_password() {
                Ok(value) => Ok(value.trim().len() > 10),
                Err(keyring::Error::NoEntry) => Ok(false),
                Err(_) => Err("无法读取系统凭据库，请检查是否已解锁".into()),
            },
            "test" => {
                request(None)?;
                Ok(true)
            }
            _ => Err("请输入有效密钥".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn request(pic: Option<&str>) -> Result<Option<Hit>, String> {
    let k = entry()?.get_password().map_err(|_| "请先保存 API Key")?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(24))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "网络初始化失败")?;
    let req = if let Some(url) = pic {
        client.post("https://api.deepseek.com/chat/completions").json(&json!({"model":"deepseek-flash","thinking":{"type":"disabled"},"response_format":{"type":"json_object"},"messages":[{"role":"user","content":[{"type":"text","text":include_str!("prompt.txt")},{"type":"image_url","image_url":{"url":url}}]}]}))
    } else {
        client.get("https://api.deepseek.com/models")
    };
    let resp = req
        .bearer_auth(k)
        .send()
        .map_err(|_| "请求 DeepSeek 失败")?;
    if !resp.status().is_success() {
        return Err(format!("DeepSeek {}", resp.status()));
    }
    if pic.is_none() {
        return Ok(None);
    }
    let v: Value = resp.json().map_err(|_| "响应格式错误")?;
    let h: Hit = serde_json::from_str(v["choices"][0]["message"]["content"].as_str().unwrap_or(""))
        .map_err(|_| "未返回有效目标")?;
    Ok(validate(h))
}
fn validate(h: Hit) -> Option<Hit> {
    let [x, y, w, b] = h.rect;
    if h.score < 0.9
        || h.score > 1.
        || w < 15
        || b < 8
        || w > 850
        || b > 200
        || x > 1000 - w
        || y > 1000 - b
    {
        return None;
    }
    match h.action.as_str() {
        "reward" if y >= 300 && y + b <= 850 => Some(h),
        "claim" | "close" if x >= 510 && y + b <= 160 => Some(h),
        _ => None,
    }
}
#[test]
fn rejects_unsafe() {
    for action in ["install", "close", "reward"] {
        assert!(validate(Hit {
            action: action.into(),
            score: 1.,
            rect: [100, 100, 100, 100]
        })
        .is_none())
    }
}
