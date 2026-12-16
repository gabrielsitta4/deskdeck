use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub struct Config {
    pub port: u16,
    pub key: String,
    pub www: PathBuf,
    #[serde(default)]
    pub game_apps: Vec<String>,
    #[serde(default)]
    pub outputs: Vec<Output>,
    pub weather: Place,
    pub pages: Vec<Page>,
}

#[derive(Deserialize, Clone)]
pub struct Place {
    pub city: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Debug)]
pub struct Output {
    pub label: String,
    pub icon: String,
    #[serde(skip_serializing)]
    pub sink: String,
}

#[derive(Deserialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub buttons: Vec<Button>,
}

#[derive(Deserialize)]
pub struct Button {
    pub label: String,
    pub icon: String,
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub shows: Option<Indicator>,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Run(String),
    Page(String),
    Games(bool),
    Output(bool),
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Indicator {
    Mic,
    Volume,
    Output,
}

#[derive(Serialize)]
pub struct DeckView<'a> {
    pages: Vec<PageView<'a>>,
}

#[derive(Serialize)]
struct PageView<'a> {
    id: &'a str,
    title: &'a str,
    buttons: Vec<ButtonView<'a>>,
}

#[derive(Serialize)]
struct ButtonView<'a> {
    label: &'a str,
    icon: &'a str,
    app: Option<&'a str>,
    page: Option<&'a str>,
    games: bool,
    shows: Option<Indicator>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        config.check_links()?;
        Ok(config)
    }

    fn check_links(&self) -> Result<(), String> {
        for button in self.pages.iter().flat_map(|page| &page.buttons) {
            if let Action::Page(target) = &button.action
                && !self.pages.iter().any(|page| &page.id == target)
            {
                return Err(format!("button \"{}\" opens unknown page \"{target}\"", button.label));
            }
        }
        Ok(())
    }

    pub fn button(&self, page: &str, index: usize) -> Option<&Button> {
        self.pages.iter().find(|p| p.id == page)?.buttons.get(index)
    }

    pub fn has_app(&self, id: &str) -> bool {
        self.pages.iter().flat_map(|page| &page.buttons).any(|button| button.app.as_deref() == Some(id))
    }

    pub fn view(&self) -> DeckView<'_> {
        let pages = self
            .pages
            .iter()
            .map(|page| PageView {
                id: &page.id,
                title: &page.title,
                buttons: page
                    .buttons
                    .iter()
                    .map(|button| ButtonView {
                        label: &button.label,
                        icon: &button.icon,
                        app: button.app.as_deref(),
                        page: match &button.action {
                            Action::Page(target) => Some(target),
                            Action::Run(_) | Action::Games(_) | Action::Output(_) => None,
                        },
                        games: button.action == Action::Games(true),
                        shows: button.shows,
                    })
                    .collect(),
            })
            .collect();
        DeckView { pages }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../deck.example.toml");

    #[test]
    fn example_config_loads() {
        let config = Config::parse(EXAMPLE).unwrap();
        assert_eq!(config.pages[0].id, "main");
        let mic = config.pages[0].buttons.iter().find(|b| b.shows == Some(Indicator::Mic)).unwrap();
        assert!(matches!(mic.action, Action::Run(_)));
        assert!(config.has_app("firefox"));
        assert!(!config.has_app("../firefox"));
    }

    #[test]
    fn unknown_page_is_rejected() {
        let text = format!("{EXAMPLE}\n[[pages]]\nid = \"extra\"\ntitle = \"Extra\"\nbuttons = [{{ label = \"Go\", icon = \"back\", page = \"nowhere\" }}]\n");
        assert!(matches!(Config::parse(&text), Err(e) if e.contains("nowhere")));
    }

    #[test]
    fn view_hides_commands() {
        let config = Config::parse(EXAMPLE).unwrap();
        let json = serde_json::to_string(&config.view()).unwrap();
        assert!(!json.contains("uwsm-app"));
        assert!(json.contains("\"label\":\"Games\",\"icon\":\"joystick\",\"app\":null,\"page\":null,\"games\":true"));
    }
}
