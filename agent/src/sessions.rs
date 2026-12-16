use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const TAIL_BYTES: u64 = 256 * 1024;
const MAX_TITLE_CHARS: usize = 120;

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Working,
    Done,
    Interrupted,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub summary: String,
    pub updated: u64,
    pub since: Option<String>,
    pub activity: Option<Activity>,
    pub unseen: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Activity {
    pub tool: String,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Finished {
    pub id: String,
    pub title: String,
    pub summary: String,
}

#[derive(Deserialize)]
struct Record {
    session_id: String,
    cwd: PathBuf,
    transcript_path: PathBuf,
    pid: u32,
}

struct Known {
    modified: SystemTime,
    session: Session,
    window: Option<u32>,
}

#[derive(Default)]
pub struct Tracker {
    known: HashMap<String, Known>,
}

#[derive(Default, PartialEq, Debug)]
struct Summary {
    status: Option<Status>,
    last_message: String,
    title: Option<String>,
    since: Option<String>,
    activity: Option<Activity>,
}

impl Tracker {
    pub fn scan(&mut self, records_dir: &Path, focused: Option<u32>) -> (Vec<Session>, Vec<Finished>) {
        let records = live_records(records_dir);
        self.known.retain(|id, _| records.iter().any(|r| &r.session_id == id));
        let mut finished = Vec::new();
        for record in &records {
            let Ok(modified) = record.transcript_path.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            let previous = self.known.get(&record.session_id);
            if previous.is_some_and(|known| known.modified == modified) {
                continue;
            }
            let Ok(tail) = read_tail(&record.transcript_path) else {
                continue;
            };
            let summary = summarize(&tail);
            let title = summary
                .title
                .or_else(|| previous.map(|known| known.session.title.clone()))
                .unwrap_or_else(|| record.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            let status = summary.status.unwrap_or(Status::Working);
            let window = previous.map_or_else(|| parent_pid(record.pid), |known| known.window);
            let just_done = status == Status::Done && previous.is_some_and(|known| known.session.status == Status::Working);
            let unseen = match status {
                Status::Done if just_done => window.is_none() || window != focused,
                Status::Done => previous.is_some_and(|known| known.session.unseen),
                Status::Working | Status::Interrupted => false,
            };
            let session = Session {
                id: record.session_id.clone(),
                title,
                status,
                summary: first_sentence(&summary.last_message),
                updated: modified.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default(),
                since: summary.since,
                activity: summary.activity,
                unseen,
            };
            if just_done && unseen {
                finished.push(Finished { id: session.id.clone(), title: session.title.clone(), summary: session.summary.clone() });
            }
            self.known.insert(record.session_id.clone(), Known { modified, session, window });
        }
        for known in self.known.values_mut().filter(|known| known.window.is_some() && known.window == focused) {
            known.session.unseen = false;
        }
        let mut sessions: Vec<Session> = self.known.values().map(|known| known.session.clone()).collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated));
        (sessions, finished)
    }

    pub fn mark_seen(&mut self, id: Option<&str>) {
        for (key, known) in &mut self.known {
            if id.is_none_or(|id| id == key) {
                known.session.unseen = false;
            }
        }
    }

    pub fn window(&self, id: &str) -> Option<u32> {
        self.known.get(id)?.window
    }
}

fn parent_pid(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn live_records(dir: &Path) -> Vec<Record> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_json::from_str::<Record>(&text).ok())
        .filter(|record| Path::new("/proc").join(record.pid.to_string()).exists())
        .collect()
}

fn read_tail(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(match (start, text.find('\n')) {
        (0, _) | (_, None) => text,
        (_, Some(cut)) => text[cut + 1..].to_owned(),
    })
}

fn summarize(tail: &str) -> Summary {
    let mut summary = Summary::default();
    let mut reached_user = false;
    for entry in tail.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let content = &entry["message"]["content"];
        match entry["type"].as_str().unwrap_or_default() {
            "agent-name" => summary.title = summary.title.or_else(|| title_from(&entry["agentName"])),
            "ai-title" => summary.title = summary.title.or_else(|| title_from(&entry["aiTitle"])),
            "assistant" => {
                if summary.status.is_none() {
                    summary.status = Some(match entry["message"]["stop_reason"].as_str() {
                        Some("end_turn") => Status::Done,
                        _ => Status::Working,
                    });
                }
                if summary.last_message.is_empty() && !reached_user {
                    summary.last_message = text_blocks(content);
                }
                if summary.activity.is_none() && summary.since.is_none() {
                    summary.activity = activity(content);
                }
            }
            "user" if entry["isMeta"] != Value::Bool(true) => {
                if summary.status.is_none() {
                    summary.status = Some(if is_interrupt(content) { Status::Interrupted } else { Status::Working });
                }
                reached_user = true;
                if summary.since.is_none() && is_prompt(content) {
                    summary.since = Some(entry["timestamp"].as_str().unwrap_or_default().to_owned());
                }
            }
            _ => {}
        }
        if summary.since.is_some() && summary.title.is_some() {
            break;
        }
    }
    summary
}

fn title_from(value: &Value) -> Option<String> {
    value.as_str().filter(|t| !t.is_empty()).map(str::to_owned)
}

fn text_blocks(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn is_prompt(content: &Value) -> bool {
    match content {
        Value::String(_) => true,
        Value::Array(blocks) => blocks.iter().any(|block| block["type"] == "text"),
        _ => false,
    }
}

fn activity(content: &Value) -> Option<Activity> {
    let call = content.as_array()?.iter().rev().find(|block| block["type"] == "tool_use")?;
    let input = &call["input"];
    let detail = match input["file_path"].as_str() {
        Some(file) => Path::new(file).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        None => ["description", "pattern", "query", "url"].iter().find_map(|key| input[*key].as_str()).unwrap_or_default().to_owned(),
    };
    Some(Activity { tool: call["name"].as_str().unwrap_or_default().to_owned(), detail: clip(&detail) })
}

fn is_interrupt(content: &Value) -> bool {
    let first_text = match content {
        Value::String(text) => Some(text.as_str()),
        Value::Array(blocks) => blocks.iter().find_map(|block| block["text"].as_str()),
        _ => None,
    };
    first_text.is_some_and(|text| text.starts_with("[Request interrupted by user"))
}

fn first_sentence(message: &str) -> String {
    let clean = message.replace("**", "").replace('`', "");
    let line = clean.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let line = line.trim_start_matches(['#', '-', ' ']);
    clip(line.find(". ").map_or(line, |end| &line[..=end]))
}

fn clip(text: &str) -> String {
    match text.char_indices().nth(MAX_TITLE_CHARS) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn lines(entries: &[Value]) -> String {
        entries.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
    }

    fn assistant(stop: &str, content: Value) -> Value {
        serde_json::json!({ "type": "assistant", "message": { "stop_reason": stop, "content": content } })
    }

    #[test]
    fn tool_call_means_working() {
        let tail = lines(&[assistant("tool_use", serde_json::json!([{ "type": "tool_use" }]))]);
        assert_eq!(summarize(&tail).status, Some(Status::Working));
    }

    #[test]
    fn end_turn_means_done_with_the_final_text() {
        let tail = lines(&[
            serde_json::json!({ "type": "ai-title", "aiTitle": "Build the panel" }),
            assistant("end_turn", serde_json::json!([{ "type": "text", "text": "Panel built. Tests pass." }])),
            assistant("end_turn", serde_json::json!([{ "type": "thinking", "thinking": "" }])),
        ]);
        let summary = summarize(&tail);
        assert_eq!(summary.status, Some(Status::Done));
        assert_eq!(summary.last_message, "Panel built. Tests pass.");
        assert_eq!(summary.title.as_deref(), Some("Build the panel"));
    }

    #[test]
    fn interrupt_is_not_done() {
        let tail = lines(&[serde_json::json!({ "type": "user", "message": { "content": [
            { "type": "text", "text": "[Request interrupted by user for tool use]" }
        ] } })]);
        assert_eq!(summarize(&tail).status, Some(Status::Interrupted));
    }

    #[test]
    fn meta_messages_do_not_change_the_status() {
        let tail = lines(&[
            assistant("tool_use", serde_json::json!([{ "type": "tool_use" }])),
            serde_json::json!({ "type": "user", "isMeta": true, "message": { "content": [{ "type": "text", "text": "skill" }] } }),
        ]);
        assert_eq!(summarize(&tail).status, Some(Status::Working));
    }

    #[test]
    fn agent_name_wins_over_ai_title() {
        let tail = lines(&[
            serde_json::json!({ "type": "ai-title", "aiTitle": "Generated" }),
            serde_json::json!({ "type": "agent-name", "agentName": "Named" }),
        ]);
        assert_eq!(summarize(&tail).title.as_deref(), Some("Named"));
    }

    #[test]
    fn working_session_reports_the_last_tool_and_when_the_prompt_came() {
        let tail = lines(&[
            serde_json::json!({ "type": "user", "timestamp": "2026-12-16T20:00:00Z", "message": { "content": "build it" } }),
            assistant("tool_use", serde_json::json!([{ "type": "tool_use", "name": "Edit", "input": { "file_path": "/repo/src/main.rs" } }])),
            serde_json::json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "ok" }] } }),
            assistant("tool_use", serde_json::json!([{ "type": "tool_use", "name": "Bash", "input": { "command": "cargo test", "description": "Run the tests" } }])),
        ]);
        let summary = summarize(&tail);
        assert_eq!(summary.status, Some(Status::Working));
        assert_eq!(summary.activity, Some(Activity { tool: "Bash".into(), detail: "Run the tests".into() }));
        assert_eq!(summary.since.as_deref(), Some("2026-12-16T20:00:00Z"));
    }

    #[test]
    fn file_tools_show_only_the_file_name() {
        let content = serde_json::json!([{ "type": "tool_use", "name": "Edit", "input": { "file_path": "/repo/src/main.rs" } }]);
        assert_eq!(activity(&content).map(|found| found.detail).as_deref(), Some("main.rs"));
    }

    fn finish(watched: bool) -> (Vec<Session>, Vec<Finished>) {
        let dir = std::env::temp_dir().join(format!("deskdeck-test-{}-{watched}", std::process::id()));
        let records = dir.join("records");
        let transcript = dir.join("transcript.jsonl");
        std::fs::create_dir_all(&records).unwrap();
        let pid = std::process::id();
        let record = serde_json::json!({ "session_id": "s", "cwd": dir, "transcript_path": transcript, "pid": pid });
        std::fs::write(records.join("s.json"), record.to_string()).unwrap();
        let write = |stop: &str, at: u64| {
            std::fs::write(&transcript, assistant(stop, serde_json::json!([{ "type": "text", "text": "Done." }])).to_string()).unwrap();
            File::options().write(true).open(&transcript).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
        };
        let focused = if watched { parent_pid(pid) } else { None };
        let mut tracker = Tracker::default();
        write("tool_use", 1);
        tracker.scan(&records, focused);
        write("end_turn", 2);
        let result = tracker.scan(&records, focused);
        std::fs::remove_dir_all(&dir).unwrap();
        result
    }

    #[test]
    fn finishing_in_the_focused_window_is_not_announced() {
        let (sessions, finished) = finish(true);
        assert!(finished.is_empty());
        assert!(!sessions[0].unseen);
    }

    #[test]
    fn finishing_elsewhere_is_announced_and_stays_unseen() {
        let (sessions, finished) = finish(false);
        assert_eq!(finished.len(), 1);
        assert!(sessions[0].unseen);
    }

    #[test]
    fn summary_is_the_first_sentence_without_markdown() {
        assert_eq!(first_sentence("**Done.** The deck works.\n\nMore."), "Done.");
        assert_eq!(first_sentence("## Result\nok"), "Result");
    }
}
