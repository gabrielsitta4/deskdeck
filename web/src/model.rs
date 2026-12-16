use serde::Deserialize;

#[derive(Deserialize, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub media: Vec<Track>,
    pub audio: Option<Levels>,
    pub sessions: Vec<Session>,
    pub weekly: Option<Weekly>,
    pub weather: Option<Weather>,
}

impl Snapshot {
    pub fn players(&self) -> Vec<Track> {
        self.media.iter().filter(|track| !track.title.is_empty()).cloned().collect()
    }
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Track {
    pub player: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub playing: bool,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Levels {
    pub volume: u8,
    pub muted: bool,
    pub mic_muted: bool,
    #[serde(default)]
    pub output: Option<Output>,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Session {
    pub title: String,
    pub project: String,
    pub status: Status,
    pub last_message: String,
    pub updated: u64,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Working,
    Done,
    Interrupted,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Weekly {
    pub percent: u8,
    pub resets_at: String,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Weather {
    pub temperature: i32,
    pub code: u8,
    pub is_day: bool,
    pub high: i32,
    pub low: i32,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Finished {
    pub title: String,
    pub summary: String,
}

#[derive(Deserialize)]
pub struct Deck {
    pub pages: Vec<Page>,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Output {
    pub label: String,
    pub icon: String,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Page {
    pub id: String,
    pub buttons: Vec<Button>,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Button {
    pub label: String,
    pub icon: String,
    #[serde(default)]
    pub app: Option<String>,
    pub page: Option<String>,
    #[serde(default)]
    pub games: bool,
    pub shows: Option<Indicator>,
}

#[derive(Deserialize, Clone, PartialEq)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub look: Look,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Poster,
    Icon,
    Name,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    Mic,
    Volume,
    Output,
}
