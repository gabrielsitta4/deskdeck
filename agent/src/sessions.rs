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
    pub project: String,
    pub status: Status,
    pub last_message: String,
    pub updated: u64,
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
}

impl Tracker {
    pub fn scan(&mut self, records_dir: &Path) -> (Vec<Session>, Vec<Finished>) {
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
            let project = record.cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let title = summary
                .title
                .or_else(|| previous.map(|known| known.session.title.clone()))
                .unwrap_or_else(|| project.clone());
            let session = Session {
                id: record.session_id.clone(),
                title,
                project,
                status: summary.status.unwrap_or(Status::Working),
                last_message: summary.last_message,
                updated: modified.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default(),
            };
            let was_working = previous.is_some_and(|known| known.session.status == Status::Working);
            if was_working && session.status == Status::Done {
                finished.push(Finished {
                    id: session.id.clone(),
                    title: session.title.clone(),
                    summary: first_sentence(&session.last_message),
                });
            }
            self.known.insert(record.session_id.clone(), Known { modified, session });
        }
        let mut sessions: Vec<Session> = self.known.values().map(|known| known.session.clone()).collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated));
        (sessions, finished)
    }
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
            }
            "user" if entry["isMeta"] != Value::Bool(true) => {
                if summary.status.is_none() {
                    summary.status = Some(if is_interrupt(content) { Status::Interrupted } else { Status::Working });
                }
                reached_user = true;
            }
            _ => {}
        }
        if reached_user && summary.title.is_some() {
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
    let sentence = line.find(". ").map_or(line, |end| &line[..=end]);
    match sentence.char_indices().nth(MAX_TITLE_CHARS) {
        Some((cut, _)) => format!("{}…", &sentence[..cut]),
        None => sentence.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn summary_is_the_first_sentence_without_markdown() {
        assert_eq!(first_sentence("**Done.** The deck works.\n\nMore."), "Done.");
        assert_eq!(first_sentence("## Result\nok"), "Result");
    }
}
