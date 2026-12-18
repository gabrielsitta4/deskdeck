use crate::Ui;
use crate::model::{Deck, Finished, Game, Snapshot};
use js_sys::{Function, Reflect, encode_uri_component};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortController, EventSource, MessageEvent, RequestCache, RequestInit, Response, UrlSearchParams};

const LINK_EVERY: Duration = Duration::from_secs(3);
const LINK_TIMEOUT: Duration = Duration::from_millis(2500);

fn key() -> String {
    let search = window().location().search().unwrap_or_default();
    UrlSearchParams::new_with_str(&search).ok().and_then(|params| params.get("key")).unwrap_or_default()
}

fn with_key(path: &str) -> String {
    let joiner = if path.contains('?') { '&' } else { '?' };
    format!("{path}{joiner}key={}", encode_uri_component(&key()))
}

pub fn segment(text: &str) -> String {
    encode_uri_component(text).into()
}

pub fn art(source: &str, version: &str) -> String {
    if source.starts_with("/api/") {
        with_key(&format!("{source}?v={}", segment(version)))
    } else {
        source.to_owned()
    }
}

fn bridge(name: &str) -> Option<(JsValue, Function)> {
    let bridge = Reflect::get(&window(), &"DeskDeck".into()).ok()?;
    let method = Reflect::get(&bridge, &name.into()).ok()?.dyn_into::<Function>().ok()?;
    Some((bridge, method))
}

pub fn expose(name: &str, run: impl Fn() + 'static) {
    let callback = Closure::<dyn Fn()>::new(run);
    let _ = Reflect::set(&window(), &name.into(), callback.as_ref());
    callback.forget();
}

pub fn alert_app(title: &str) {
    if let Some((bridge, notify)) = bridge("notify") {
        let _ = notify.call1(&bridge, &title.into());
    }
}

pub fn dim_screen(on: bool) {
    if let Some((bridge, dim)) = bridge("dim") {
        let _ = dim.call1(&bridge, &on.into());
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Battery {
    pub level: u8,
    pub plugged: bool,
}

pub fn battery() -> Option<Battery> {
    let call = |name: &str| bridge(name).and_then(|(bridge, method)| method.call0(&bridge).ok());
    Some(Battery { level: call("batteryLevel")?.as_f64()? as u8, plugged: call("plugged")?.as_bool()? })
}

pub fn watch_battery(ui: Ui) {
    let read = move || {
        let now = battery();
        if ui.battery.get_untracked() != now {
            ui.battery.set(now);
        }
    };
    read();
    expose("deskdeckBattery", read);
}

pub fn app_icon(id: &str) -> String {
    with_key(&format!("/api/icon/{}", segment(id)))
}

pub fn cover(id: &str) -> String {
    with_key(&format!("/api/cover/{}", segment(id)))
}

pub fn load_games(ui: Ui) {
    spawn_local(async move {
        let Ok(reply) = JsFuture::from(window().fetch_with_str(&with_key("/api/games"))).await else { return };
        let Ok(reply) = reply.dyn_into::<Response>() else { return };
        let Ok(body) = reply.text() else { return };
        let Some(text) = JsFuture::from(body).await.ok().and_then(|value| value.as_string()) else { return };
        if let Ok(games) = serde_json::from_str::<Vec<Game>>(&text) {
            ui.games.set(games);
        }
    });
}

pub fn post(path: String) {
    spawn_local(send(path));
}

pub async fn send(path: String) {
    let init = RequestInit::new();
    init.set_method("POST");
    let _ = JsFuture::from(window().fetch_with_str_and_init(&with_key(&path), &init)).await;
}

pub fn connect(ui: Ui) {
    let Ok(source) = EventSource::new(&with_key("/api/stream")) else { return };
    listen(&source, "deck", move |text| {
        if let Ok(deck) = serde_json::from_str::<Deck>(&text) {
            ui.load_deck(deck);
        }
    });
    listen(&source, "state", move |text| {
        if let Ok(snapshot) = serde_json::from_str::<Snapshot>(&text) {
            ui.snapshot.set(snapshot);
        }
    });
    listen(&source, "finished", move |text| {
        if let Ok(done) = serde_json::from_str::<Finished>(&text) {
            ui.notify(done);
        }
    });
}

fn listen(source: &EventSource, name: &str, handle: impl Fn(String) + 'static) {
    let callback = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
        if let Some(text) = event.data().as_string() {
            handle(text);
        }
    });
    let _ = source.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref());
    callback.forget();
}

pub fn watch_link(ui: Ui) {
    let served = StoredValue::new(None::<String>);
    let check = move || {
        spawn_local(async move {
            let online = ping(served).await;
            if ui.online.get_untracked() != Some(online) {
                ui.online.set(Some(online));
            }
        })
    };
    check();
    let _ = set_interval_with_handle(check, LINK_EVERY);
}

async fn ping(served: StoredValue<Option<String>>) -> bool {
    let init = RequestInit::new();
    init.set_method("HEAD");
    init.set_cache(RequestCache::NoStore);
    let abort = AbortController::new().ok();
    if let Some(controller) = &abort {
        init.set_signal(Some(&controller.signal()));
    }
    let timer = abort.and_then(|controller| set_timeout_with_handle(move || controller.abort(), LINK_TIMEOUT).ok());
    let url = format!("/?ping={}", js_sys::Date::now());
    let reply = JsFuture::from(window().fetch_with_str_and_init(&url, &init)).await;
    if let Some(timer) = timer {
        timer.clear();
    }
    let Ok(reply) = reply.and_then(|value| value.dyn_into::<Response>()) else { return false };
    if !reply.ok() {
        return false;
    }
    let version = reply.headers().get("etag").ok().flatten();
    if served.get_value().is_some_and(|before| version.as_ref().is_some_and(|now| *now != before)) {
        let _ = window().location().reload();
    }
    if version.is_some() {
        served.set_value(version);
    }
    true
}
