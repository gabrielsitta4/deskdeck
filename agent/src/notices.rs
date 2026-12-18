use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::process::Command;

pub const CLAUDE: &str = "Claude Code";
const KEEP: usize = 20;
const DISMISSED: &str = "dismissed";

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Notice {
    pub key: String,
    pub title: String,
    pub body: String,
    pub at: u64,
}

#[derive(Deserialize)]
struct Row {
    key: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    ts: f64,
    #[serde(default)]
    closed_reason: Option<String>,
}

pub fn recent(dir: &Path) -> Vec<Notice> {
    let rows = ["live.json", "history.json"].into_iter().flat_map(|name| rows(&dir.join(name))).collect();
    pick(rows)
}

fn rows(file: &Path) -> Vec<Row> {
    std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn pick(rows: Vec<Row>) -> Vec<Notice> {
    let mut notices: Vec<Notice> = Vec::new();
    for row in rows {
        if from_claude(&row.summary) || notices.iter().any(|notice| notice.key == row.key) {
            continue;
        }
        if row.closed_reason.as_deref() != Some(DISMISSED) {
            notices.push(Notice { key: row.key, title: row.summary, body: row.body, at: row.ts as u64 });
        }
    }
    notices.sort_by_key(|notice| std::cmp::Reverse(notice.at));
    notices.truncate(KEEP);
    notices
}

fn from_claude(summary: &str) -> bool {
    summary.strip_prefix(CLAUDE).is_some_and(|rest| rest.is_empty() || rest.starts_with(" · "))
}

pub async fn dismiss(title: &str) -> bool {
    Command::new("omarchy-shell").args(["-q", "notifications", "dismiss", title]).status().await.is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, summary: &str, ts: f64, closed: Option<&str>) -> Row {
        Row { key: key.into(), summary: summary.into(), body: String::new(), ts, closed_reason: closed.map(str::to_owned) }
    }

    #[test]
    fn keeps_unseen_notices_newest_first() {
        let notices = pick(vec![row("a", "Discord", 10.0, Some("expired")), row("b", "Firefox", 20.0, None)]);
        assert_eq!(notices.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    }

    #[test]
    fn drops_claude_and_notices_closed_on_the_pc() {
        let notices = pick(vec![row("a", CLAUDE, 10.0, None), row("b", "Firefox", 20.0, Some(DISMISSED))]);
        assert!(notices.is_empty());
    }

    #[test]
    fn drops_claude_with_session_title_but_keeps_other_claude_titles() {
        let notices = pick(vec![row("a", "Claude Code · deskdeck", 10.0, None), row("b", "Claude Code encontrou um erro", 20.0, None)]);
        assert_eq!(notices.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn same_key_shows_once() {
        let notices = pick(vec![row("a", "Discord", 10.0, None), row("a", "Discord", 10.0, Some(DISMISSED))]);
        assert_eq!(notices.len(), 1);
    }
}
