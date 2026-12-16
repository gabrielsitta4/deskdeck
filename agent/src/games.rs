use serde::Serialize;
use std::path::{Path, PathBuf};

const STEAM_TOOLS: [&str; 3] = ["Proton", "Steam Linux Runtime", "Steamworks Common Redistributables"];
const POSTER: &str = "library_600x900.jpg";
const CAPSULE: &str = "library_capsule.jpg";
const ICON_SIZES: [&str; 8] = ["scalable", "512x512", "256x256", "128x128", "96x96", "64x64", "48x48", "symbolic"];
const ICON_KINDS: [&str; 2] = ["svg", "png"];

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Poster,
    Icon,
    Name,
}

#[derive(Serialize, Debug)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub look: Look,
    #[serde(skip)]
    pub art: Option<PathBuf>,
    #[serde(skip)]
    pub launch: String,
}

pub struct Places {
    pub steam: PathBuf,
    pub applications: Vec<PathBuf>,
    pub icon_themes: Vec<PathBuf>,
    pub pixmaps: PathBuf,
}

impl Places {
    pub fn new(home: &Path) -> Self {
        Self {
            steam: home.join(".local/share/Steam"),
            applications: vec![home.join(".local/share/applications"), "/usr/share/applications".into()],
            icon_themes: vec![home.join(".local/share/icons/hicolor"), "/usr/share/icons/hicolor".into()],
            pixmaps: "/usr/share/pixmaps".into(),
        }
    }
}

pub fn installed(places: &Places, apps: &[String]) -> Vec<Game> {
    let mut games: Vec<Game> = steam_games(&places.steam)
        .into_iter()
        .chain(apps.iter().filter_map(|id| desktop_game(places, id)))
        .collect();
    games.sort_by_key(|game| game.name.to_lowercase());
    games
}

pub fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|ext| ext.to_str()) {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn steam_games(root: &Path) -> Vec<Game> {
    let libraries = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf"))
        .map(|text| values(&text, "path"))
        .unwrap_or_default();
    libraries
        .iter()
        .flat_map(|library| manifests(Path::new(library)))
        .filter_map(|manifest| {
            let id = values(&manifest, "appid").into_iter().next()?;
            let name = values(&manifest, "name").into_iter().next()?;
            if !id.bytes().all(|byte| byte.is_ascii_digit()) || STEAM_TOOLS.iter().any(|tool| name.starts_with(tool)) {
                return None;
            }
            let art = steam_poster(root, &id);
            Some(Game {
                look: if art.is_some() { Look::Poster } else { Look::Name },
                launch: format!("uwsm-app -- steam steam://rungameid/{id}"),
                art,
                id,
                name,
            })
        })
        .collect()
}

fn values(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('"').collect();
            (parts.len() >= 4 && parts[1] == key).then(|| parts[3].to_owned())
        })
        .collect()
}

fn manifests(library: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(library.join("steamapps")) else { return Vec::new() };
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .collect()
}

fn steam_poster(root: &Path, id: &str) -> Option<PathBuf> {
    let dir = root.join("appcache/librarycache").join(id);
    let top = dir.join(POSTER);
    if top.is_file() {
        return Some(top);
    }
    let subdirs: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    [POSTER, CAPSULE].iter().find_map(|file| subdirs.iter().map(|subdir| subdir.join(file)).find(|path| path.is_file()))
}

pub fn app_icon(places: &Places, id: &str) -> Option<PathBuf> {
    entry_icon(places, &desktop_entry(&desktop_text(places, id)?))
}

fn entry_icon(places: &Places, entry: &[(&str, &str)]) -> Option<PathBuf> {
    entry.iter().find(|(key, _)| *key == "Icon").and_then(|(_, icon)| find_icon(places, icon))
}

fn desktop_text(places: &Places, id: &str) -> Option<String> {
    let file = places.applications.iter().map(|dir| dir.join(format!("{id}.desktop"))).find(|path| path.is_file())?;
    std::fs::read_to_string(file).ok()
}

fn desktop_game(places: &Places, id: &str) -> Option<Game> {
    let text = desktop_text(places, id)?;
    let entry = desktop_entry(&text);
    let name = entry.iter().find(|(key, _)| *key == "Name")?.1.to_owned();
    let art = entry_icon(places, &entry);
    Some(Game {
        id: id.to_owned(),
        name,
        look: if art.is_some() { Look::Icon } else { Look::Name },
        art,
        launch: format!("uwsm-app -- {id}.desktop"),
    })
}

fn desktop_entry(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect()
}

fn find_icon(places: &Places, icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        return Some(PathBuf::from(icon)).filter(|path| path.is_file());
    }
    let themed = places.icon_themes.iter().flat_map(|theme| ICON_SIZES.iter().map(move |size| theme.join(size).join("apps")));
    themed
        .chain(std::iter::once(places.pixmaps.clone()))
        .flat_map(|dir| ICON_KINDS.iter().map(move |kind| dir.join(format!("{icon}.{kind}"))))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("deskdeck-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn manifest(id: &str, name: &str) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"LastPlayed\"\t\t\"1\"\n}}\n")
    }

    fn places(root: &Path) -> Places {
        Places {
            steam: root.join("steam"),
            applications: vec![root.join("apps")],
            icon_themes: vec![root.join("icons")],
            pixmaps: root.join("pixmaps"),
        }
    }

    #[test]
    fn steam_games_skip_tools_and_find_posters_in_hashed_folders() {
        let root = scratch("steam");
        let steam = root.join("steam");
        write(&steam.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", steam.display()));
        write(&steam.join("steamapps/appmanifest_20.acf"), &manifest("20", "zeta"));
        write(&steam.join("steamapps/appmanifest_10.acf"), &manifest("10", "Alpha"));
        write(&steam.join("steamapps/appmanifest_30.acf"), &manifest("30", "Proton Experimental"));
        write(&steam.join("appcache/librarycache/10/library_600x900.jpg"), "a");
        write(&steam.join("appcache/librarycache/20/abc/library_capsule.jpg"), "b");
        let games = installed(&places(&root), &[]);
        let names: Vec<&str> = games.iter().map(|game| game.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "zeta"]);
        assert!(games[1].art.as_ref().unwrap().ends_with("abc/library_capsule.jpg"));
        assert_eq!(games[0].launch, "uwsm-app -- steam steam://rungameid/10");
        assert_eq!(games[0].look, Look::Poster);
    }

    #[test]
    fn desktop_games_use_the_entry_name_and_themed_icon() {
        let root = scratch("desktop");
        write(&root.join("apps/maker.launcher.desktop"), "[Desktop Entry]\nName=Maker Launcher\nIcon=maker\nExec=maker %u\n[Desktop Action editor]\nName=Editor\n");
        write(&root.join("apps/bare.desktop"), "[Desktop Entry]\nName=Bare\n");
        write(&root.join("icons/128x128/apps/maker.png"), "p");
        let games = installed(&places(&root), &["maker.launcher".into(), "bare".into(), "missing".into()]);
        assert_eq!(games.len(), 2);
        assert_eq!((games[1].name.as_str(), games[1].look), ("Maker Launcher", Look::Icon));
        assert_eq!(games[1].launch, "uwsm-app -- maker.launcher.desktop");
        assert_eq!(games[0].look, Look::Name);
    }

    #[test]
    fn app_icon_prefers_the_first_theme() {
        let root = scratch("app-icon");
        let mut places = places(&root);
        places.icon_themes.push(root.join("system"));
        write(&root.join("apps/editor.desktop"), "[Desktop Entry]\nName=Editor\nIcon=editor\n");
        write(&root.join("system/scalable/apps/editor.svg"), "s");
        write(&root.join("icons/scalable/apps/editor.svg"), "t");
        assert_eq!(app_icon(&places, "editor"), Some(root.join("icons/scalable/apps/editor.svg")));
        assert_eq!(app_icon(&places, "missing"), None);
    }
}
