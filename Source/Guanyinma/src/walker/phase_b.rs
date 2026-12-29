//! Phase B helpers: app buckets, skip-bigram function words, session window.
use std::time::{Duration, Instant};

pub(crate) const SESSION_WORD_LIMIT: usize = 30;
pub(crate) const SESSION_TTL: Duration = Duration::from_secs(5 * 60);

pub(crate) fn app_bucket(app_id: &str) -> String {
    let id = app_id.trim().to_ascii_lowercase();
    if id.is_empty() {
        return String::new();
    }
    const DEVELOPER: &[&str] = &[
        "com.apple.dt.xcode",
        "com.microsoft.vscode",
        "com.todesktop.230313mzl4w4u92",
        "com.apple.terminal",
        "com.googlecode.iterm2",
        "dev.warp.warp-stable",
        "com.sublimetext.4",
        "com.jetbrains.intellij",
        "com.jetbrains.pycharm",
        "com.jetbrains.rustrover",
        "com.zed.zed",
        "com.openai.codex",
        "com.anthropic.claudefordesktop",
    ];
    const BROWSER: &[&str] = &[
        "com.apple.safari",
        "com.google.chrome",
        "org.mozilla.firefox",
        "com.microsoft.edgemac",
        "company.thebrowser.browser",
        "com.brave.browser",
    ];
    const CHAT: &[&str] = &[
        "com.apple.mobilesms",
        "com.tinyspeck.slackmacgap",
        "ru.keepcoder.telegram",
        "com.hnc.discord",
        "jp.naver.line.mac",
        "com.tencent.xinwechat",
        "net.whatsapp.whatsapp",
        "com.facebook.archon",
    ];
    if DEVELOPER
        .iter()
        .any(|item| id == *item || id.starts_with(&format!("{item}.")))
        || id.contains("xcode")
        || id.contains("vscode")
        || id.contains("jetbrains")
        || id.contains("terminal")
    {
        "developer".into()
    } else if BROWSER.iter().any(|item| id == *item)
        || id.contains("safari")
        || id.contains("chrome")
    {
        "browser".into()
    } else if CHAT.iter().any(|item| id == *item) || id.contains("slack") || id.contains("telegram")
    {
        "chat".into()
    } else {
        "other".into()
    }
}

pub(crate) fn is_function_word(text: &str) -> bool {
    matches!(
        text,
        "的" | "了"
            | "是"
            | "在"
            | "和"
            | "與"
            | "或"
            | "也"
            | "就"
            | "都"
            | "很"
            | "會"
            | "要"
            | "把"
            | "被"
            | "讓"
            | "給"
            | "對"
            | "從"
            | "到"
            | "著"
            | "過"
            | "嗎"
            | "呢"
            | "吧"
            | "啊"
            | "呀"
            | "喔"
            | "啦"
            | "嘛"
            | "之"
            | "其"
            | "而"
            | "則"
            | "且"
            | "並"
            | "及"
            | "以"
            | "於"
            | "為"
            | "所"
            | "這"
            | "那"
            | "個"
            | "些"
            | "等"
            | "又"
            | "再"
            | "還"
            | "已"
            | "將"
            | "向"
    )
}

pub(crate) fn prune_session(
    words: &mut std::collections::VecDeque<(String, Instant)>,
    now: Instant,
) {
    while words
        .front()
        .is_some_and(|(_, seen)| now.duration_since(*seen) > SESSION_TTL)
    {
        words.pop_front();
    }
    while words.len() > SESSION_WORD_LIMIT {
        words.pop_front();
    }
}

pub(crate) fn session_weight(
    words: &std::collections::VecDeque<(String, Instant)>,
    word: &str,
    now: Instant,
) -> f64 {
    let mut weight: f64 = 0.0;
    let total = words.len().max(1) as f64;
    for (index, (seen, at)) in words.iter().enumerate() {
        if seen == word && now.duration_since(*at) <= SESSION_TTL {
            let recency = (index + 1) as f64 / total;
            weight += 0.28 * (0.45 + 0.55 * recency);
        }
    }
    weight.min(0.95)
}

pub(crate) fn recency_factor(index: usize, len: usize) -> f64 {
    if len == 0 {
        return 1.0;
    }
    0.55 + 0.45 * ((index + 1) as f64 / len as f64)
}
