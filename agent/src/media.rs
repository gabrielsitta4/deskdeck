use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::proxy::CacheProperties;
use zbus::OwnedVariant;
use zbus::{Connection, fdo::DBusProxy, proxy};

const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";

#[proxy(interface = "org.mpris.MediaPlayer2.Player", default_path = "/org/mpris/MediaPlayer2")]
trait Player {
    fn play_pause(&self) -> zbus::Result<()>;
    fn next(&self) -> zbus::Result<()>;
    fn previous(&self) -> zbus::Result<()>;
    #[zbus(property)]
    fn playback_status(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn metadata(&self) -> zbus::Result<HashMap<String, OwnedVariant>>;
}

#[proxy(interface = "org.mpris.MediaPlayer2", default_path = "/org/mpris/MediaPlayer2")]
trait App {
    #[zbus(property)]
    fn identity(&self) -> zbus::Result<String>;
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Track {
    pub player: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub playing: bool,
    #[serde(skip)]
    pub art_file: Option<PathBuf>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    PlayPause,
    Next,
    Previous,
}

pub async fn tracks(bus: &Connection) -> zbus::Result<Vec<Track>> {
    let names = DBusProxy::new(bus).await?.list_names().await?;
    let mut tracks = Vec::new();
    for name in names.iter().map(|n| n.as_str()).filter(|n| n.starts_with(PLAYER_PREFIX)) {
        if let Ok(Some(track)) = read_track(bus, name).await {
            tracks.push(track);
        }
    }
    tracks.sort_by_key(|track| !track.playing);
    Ok(tracks)
}

async fn read_track(bus: &Connection, name: &str) -> zbus::Result<Option<Track>> {
    let player = player(bus, name).await?;
    let meta = player.metadata().await?;
    let Some(title) = text(&meta, "xesam:title").filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let app = AppProxy::builder(bus)
        .destination(name.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await?
        .identity()
        .await
        .unwrap_or_else(|_| name.trim_start_matches(PLAYER_PREFIX).to_owned());
    let art_url = text(&meta, "mpris:artUrl").unwrap_or_default();
    let (art, art_file) = art_source(name, &art_url);
    Ok(Some(Track {
        player: name.to_owned(),
        app,
        title,
        artist: list(&meta, "xesam:artist").join(", "),
        art,
        playing: player.playback_status().await? == "Playing",
        art_file,
    }))
}

pub async fn control(bus: &Connection, name: &str, command: Command) -> zbus::Result<()> {
    if !name.starts_with(PLAYER_PREFIX) {
        return Err(zbus::Error::Failure(format!("not a media player: {name}")));
    }
    let player = player(bus, name).await?;
    match command {
        Command::PlayPause => player.play_pause().await,
        Command::Next => player.next().await,
        Command::Previous => player.previous().await,
    }
}

async fn player<'a>(bus: &Connection, name: &str) -> zbus::Result<PlayerProxy<'a>> {
    PlayerProxy::builder(bus)
        .destination(name.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

fn text(meta: &HashMap<String, OwnedVariant>, key: &str) -> Option<String> {
    String::try_from(meta.get(key)?.try_clone().ok()?).ok()
}

fn list(meta: &HashMap<String, OwnedVariant>, key: &str) -> Vec<String> {
    meta.get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .unwrap_or_default()
}

fn art_source(player: &str, url: &str) -> (Option<String>, Option<PathBuf>) {
    if url.starts_with("https://") || url.starts_with("http://") {
        return (Some(url.to_owned()), None);
    }
    let Some(path) = url.strip_prefix("file://").map(PathBuf::from) else {
        return (None, None);
    };
    let is_image = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"));
    if is_image {
        (Some(format!("/api/art/{player}")), Some(path))
    } else {
        (None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_art_is_passed_through() {
        let (art, file) = art_source("org.mpris.MediaPlayer2.spotify", "https://i.scdn.co/image/abc");
        assert_eq!(art.as_deref(), Some("https://i.scdn.co/image/abc"));
        assert!(file.is_none());
    }

    #[test]
    fn local_art_is_served_by_the_agent() {
        let (art, file) = art_source("org.mpris.MediaPlayer2.firefox.instance_1_785", "file:///tmp/firefox-mpris/cover.png");
        assert_eq!(art.as_deref(), Some("/api/art/org.mpris.MediaPlayer2.firefox.instance_1_785"));
        assert_eq!(file, Some(PathBuf::from("/tmp/firefox-mpris/cover.png")));
    }

    #[test]
    fn local_files_that_are_not_images_are_refused() {
        assert_eq!(art_source("org.mpris.MediaPlayer2.x", "file:///home/you/.ssh/id_ed25519"), (None, None));
    }
}
