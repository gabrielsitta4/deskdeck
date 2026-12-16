mod audio;
mod config;
mod games;
mod hyprland;
mod media;
mod notices;
mod sessions;
mod usage;
mod weather;

use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use config::{Action, Config};
use futures_util::stream::{self, Stream, StreamExt};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::{BroadcastStream, WatchStream};
use tower_http::services::ServeDir;

const TICK: Duration = Duration::from_secs(1);
const WEATHER_EVERY: Duration = Duration::from_secs(15 * 60);
const CLIENT_RETRY: Duration = Duration::from_secs(2);

#[derive(Serialize, Clone, PartialEq, Default)]
struct Snapshot {
    media: Vec<media::Track>,
    audio: Option<audio::Levels>,
    sessions: Vec<sessions::Session>,
    weekly: Option<usage::Weekly>,
    weather: Option<weather::Weather>,
    notices: Vec<notices::Notice>,
}

struct Shared {
    config: Config,
    places: games::Places,
    bus: zbus::Connection,
    snapshot: watch::Sender<Snapshot>,
    finished: broadcast::Sender<sessions::Finished>,
    audio_changes: AtomicU64,
    tracker: Mutex<sessions::Tracker>,
}

type App = Arc<Shared>;

#[derive(Deserialize)]
struct KeyParam {
    #[serde(default)]
    key: String,
}

#[tokio::main]
async fn main() {
    let home = PathBuf::from(std::env::var("HOME").expect("HOME is not set"));
    let config = Config::load(&home.join(".config/deskdeck/deck.toml")).unwrap_or_else(|e| {
        eprintln!("config error: {e}");
        std::process::exit(1);
    });
    let bus = zbus::Connection::session().await.expect("no D-Bus session bus");
    let app: App = Arc::new(Shared {
        config,
        places: games::Places::new(&home),
        bus,
        snapshot: watch::Sender::new(Snapshot::default()),
        finished: broadcast::Sender::new(16),
        audio_changes: AtomicU64::new(0),
        tracker: Mutex::default(),
    });

    tokio::spawn(watch_pc(app.clone(), home));
    tokio::spawn(watch_weather(app.clone()));

    let api = Router::new()
        .route("/stream", get(stream_state))
        .route("/press/{page}/{index}", post(press))
        .route("/media/{player}/{command}", post(control_media))
        .route("/volume/{level}", post(set_volume))
        .route("/art/{player}", get(art))
        .route("/games", get(list_games))
        .route("/cover/{id}", get(game_cover))
        .route("/icon/{app}", get(app_icon))
        .route("/game/{id}", post(play_game))
        .route("/dismiss/{key}", post(dismiss_notice))
        .route("/open/{id}", post(open_session))
        .route("/seen", post(see_all))
        .route_layer(middleware::from_fn_with_state(app.clone(), require_key));
    let router = Router::new()
        .nest("/api", api)
        .fallback_service(ServeDir::new(&app.config.www))
        .with_state(app.clone());

    let address = ("0.0.0.0", app.config.port);
    let listener = tokio::net::TcpListener::bind(address).await.expect("port is taken");
    println!("deskdeck listening on port {}", app.config.port);
    axum::serve(listener, router).await.expect("server stopped");
}

async fn watch_pc(app: App, home: PathBuf) {
    let records_dir = home.join(".claude/state/sessions");
    let usage_file = home.join(".cache/claude-statusline/usage.json");
    let notices_dir = home.join(".local/state/omarchy/notifications");
    let mut ticker = tokio::time::interval(TICK);
    loop {
        ticker.tick().await;
        let changes = app.audio_changes.load(Ordering::Relaxed);
        let (media, audio, focused) = tokio::join!(media::tracks(&app.bus), audio::levels(&app.config.outputs), hyprland::focused_pid());
        let media = media.unwrap_or_else(|e| {
            eprintln!("media: {e}");
            Vec::new()
        });
        let (sessions, finished) = app.tracker.lock().expect("tracker lock").scan(&records_dir, focused);
        let weekly = usage::weekly(&usage_file);
        let notices = notices::recent(&notices_dir);
        app.snapshot.send_if_modified(|current| {
            let audio = if app.audio_changes.load(Ordering::Relaxed) == changes { audio } else { current.audio.clone() };
            let next = Snapshot { media, audio, sessions, weekly, weather: current.weather.clone(), notices };
            let changed = *current != next;
            if changed {
                *current = next;
            }
            changed
        });
        for done in finished {
            let _ = app.finished.send(done);
        }
    }
}

async fn watch_weather(app: App) {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().expect("http client");
    let mut ticker = tokio::time::interval(WEATHER_EVERY);
    loop {
        ticker.tick().await;
        match weather::fetch(&client, &app.config.weather).await {
            Ok(now) => {
                app.snapshot.send_modify(|current| current.weather = Some(now));
            }
            Err(e) => eprintln!("weather: {e}"),
        }
    }
}

async fn require_key(State(app): State<App>, Query(param): Query<KeyParam>, request: Request, next: Next) -> Response {
    if param.key == app.config.key {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

async fn stream_state(State(app): State<App>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let deck = Event::default().event("deck").retry(CLIENT_RETRY).json_data(app.config.view());
    let states = WatchStream::new(app.snapshot.subscribe()).map(|snapshot| Event::default().event("state").json_data(snapshot));
    let finished = BroadcastStream::new(app.finished.subscribe())
        .filter_map(|done| async move { done.ok() })
        .map(|done| Event::default().event("finished").json_data(done));
    let events = stream::iter([deck])
        .chain(stream::select(states, finished))
        .filter_map(|event| async move { event.inspect_err(|e| eprintln!("stream: {e}")).ok() })
        .map(Ok);
    Sse::new(events).keep_alive(KeepAlive::default())
}

async fn press(State(app): State<App>, Path((page, index)): Path<(String, usize)>) -> StatusCode {
    let Some(button) = app.config.button(&page, index) else {
        return StatusCode::NOT_FOUND;
    };
    match &button.action {
        Action::Run(command) => run_detached(command),
        Action::Output(_) => {
            let switched = audio::next_output(&app.config.outputs).await;
            app.audio_changes.fetch_add(1, Ordering::Relaxed);
            refresh_audio(&app).await;
            outcome(switched)
        }
        Action::Page(_) | Action::Games(_) => StatusCode::BAD_REQUEST,
    }
}

async fn set_volume(State(app): State<App>, Path(level): Path<u8>) -> StatusCode {
    let level = level.min(100);
    let set = audio::set_volume(level).await;
    app.audio_changes.fetch_add(1, Ordering::Relaxed);
    if set {
        app.snapshot.send_if_modified(|current| {
            let Some(levels) = current.audio.as_mut().filter(|levels| levels.volume != level || levels.muted) else { return false };
            levels.volume = level;
            levels.muted = false;
            true
        });
    }
    outcome(set)
}

fn outcome(done: bool) -> StatusCode {
    if done { StatusCode::NO_CONTENT } else { StatusCode::INTERNAL_SERVER_ERROR }
}

async fn refresh_audio(app: &Shared) {
    let audio = audio::levels(&app.config.outputs).await;
    app.snapshot.send_if_modified(|current| {
        let changed = current.audio != audio;
        current.audio = audio;
        changed
    });
}

fn find_game(app: &Shared, id: &str) -> Option<games::Game> {
    games::installed(&app.places, &app.config.game_apps).into_iter().find(|game| game.id == id)
}

async fn list_games(State(app): State<App>) -> Json<Vec<games::Game>> {
    Json(games::installed(&app.places, &app.config.game_apps))
}

async fn game_cover(State(app): State<App>, Path(id): Path<String>) -> Response {
    image(find_game(&app, &id).and_then(|game| game.art), "max-age=86400").await
}

async fn app_icon(State(app): State<App>, Path(id): Path<String>) -> Response {
    image(app.config.has_app(&id).then(|| games::app_icon(&app.places, &id)).flatten(), "no-cache").await
}

async fn image(file: Option<std::path::PathBuf>, cache: &'static str) -> Response {
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, games::content_type(&file)), (header::CACHE_CONTROL, cache)], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn play_game(State(app): State<App>, Path(id): Path<String>) -> StatusCode {
    match find_game(&app, &id) {
        Some(game) => run_detached(&game.launch),
        None => StatusCode::NOT_FOUND,
    }
}

async fn dismiss_notice(State(app): State<App>, Path(key): Path<String>) -> StatusCode {
    let title = app.snapshot.borrow().notices.iter().find(|notice| notice.key == key).map(|notice| notice.title.clone());
    match title {
        Some(title) => outcome(notices::dismiss(&title).await),
        None => StatusCode::NOT_FOUND,
    }
}

async fn open_session(State(app): State<App>, Path(id): Path<String>) -> StatusCode {
    let window = app.tracker.lock().expect("tracker lock").window(&id);
    mark_seen(&app, Some(&id));
    match window {
        Some(pid) => outcome(hyprland::focus(pid).await),
        None => StatusCode::NOT_FOUND,
    }
}

async fn see_all(State(app): State<App>) -> StatusCode {
    mark_seen(&app, None);
    outcome(notices::dismiss(notices::CLAUDE).await)
}

fn mark_seen(app: &Shared, id: Option<&str>) {
    app.tracker.lock().expect("tracker lock").mark_seen(id);
    app.snapshot.send_if_modified(|current| {
        let mut changed = false;
        for session in current.sessions.iter_mut().filter(|session| session.unseen && id.is_none_or(|id| id == session.id)) {
            session.unseen = false;
            changed = true;
        }
        changed
    });
}

fn run_detached(command: &str) -> StatusCode {
    let spawned = tokio::process::Command::new("sh")
        .args(["-c", command])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match spawned {
        Ok(mut child) => {
            tokio::spawn(async move { child.wait().await });
            StatusCode::NO_CONTENT
        }
        Err(e) => {
            eprintln!("run {command}: {e}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

async fn control_media(
    State(app): State<App>,
    Path((player, command)): Path<(String, String)>,
) -> Result<StatusCode, (StatusCode, String)> {
    let command: media::Command = serde_json::from_value(serde_json::Value::String(command))
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    media::control(&app.bus, &player, command)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))
}

async fn art(State(app): State<App>, Path(player): Path<String>) -> Response {
    let file = app.snapshot.borrow().media.iter().find(|track| track.player == player).and_then(|track| track.art_file.clone());
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => ([(header::CACHE_CONTROL, "no-cache")], bytes).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
