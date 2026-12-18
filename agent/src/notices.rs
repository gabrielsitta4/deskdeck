use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::process::Command;

pub const CLAUDE: &str = "Claude Code";
const BROWSER_PERMISSION: &str = "O Claude precisa da sua permissão";
const BROWSER_QUESTION: &str = "O Claude tem uma pergunta";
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
        if from_claude(&row) || notices.iter().any(|notice| notice.key == row.key) {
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

fn from_claude(row: &Row) -> bool {
    row.summary.starts_with(CLAUDE) || row.summary.starts_with(BROWSER_PERMISSION) || row.body.starts_with(BROWSER_QUESTION)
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
    fn drops_terminal_and_browser_claude_notices_but_keeps_finished_browser_sessions() {
        let question = Row { body: "O Claude tem uma pergunta · Silksong".into(), ..row("d", "Paridade cheat menu", 40.0, None) };
        let notices = pick(vec![
            row("a", "Claude Code · deskdeck", 10.0, None),
            row("b", "Claude Code encontrou um erro: Menus de cheat do GME", 20.0, None),
            row("c", "O Claude precisa da sua permissão: Bash", 30.0, None),
            question,
            row("e", "Cartão de Natal", 50.0, None),
        ]);
        assert_eq!(notices.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(), ["e"]);
    }

    #[test]
    fn same_key_shows_once() {
        let notices = pick(vec![row("a", "Discord", 10.0, None), row("a", "Discord", 10.0, Some(DISMISSED))]);
        assert_eq!(notices.len(), 1);
    }
}
