use js_sys::{Date, Object, Reflect};
use leptos::prelude::window;
use std::sync::OnceLock;
use wasm_bindgen::JsValue;

pub struct Text {
    pub morning: &'static str,
    pub afternoon: &'static str,
    pub evening: &'static str,
    pub nothing_playing: &'static str,
    pub deck: &'static str,
    pub sessions: &'static str,
    pub open_one: &'static str,
    pub open_many: &'static str,
    pub no_sessions: &'static str,
    pub working: &'static str,
    pub done: &'static str,
    pub interrupted: &'static str,
    pub stopped_by_you: &'static str,
    pub new_mark: &'static str,
    pub new_one: &'static str,
    pub new_many: &'static str,
    pub open_on_pc: &'static str,
    pub editing: &'static str,
    pub reading: &'static str,
    pub searching: &'static str,
    pub looking_up: &'static str,
    pub just_now: &'static str,
    pub minutes_ago: &'static str,
    pub hours_ago: &'static str,
    pub ready: &'static str,
    pub ready_many: &'static str,
    pub and: &'static str,
    pub more: &'static str,
    pub close: &'static str,
    pub phone: &'static str,
    pub games: &'static str,
    pub installed: &'static str,
    pub on: &'static str,
    pub muted: &'static str,
    pub connecting: &'static str,
    pub connected: &'static str,
    pub offline: &'static str,
    pub previous: &'static str,
    pub play_pause: &'static str,
    pub next: &'static str,
    pub skies: [&'static str; 8],
}

const EN: Text = Text {
    morning: "Good morning",
    afternoon: "Good afternoon",
    evening: "Good evening",
    nothing_playing: "Nothing playing",
    deck: "Deck",
    sessions: "Sessions",
    open_one: "1 open",
    open_many: "{n} open",
    no_sessions: "No sessions open",
    working: "Working",
    done: "Done",
    interrupted: "Stopped",
    stopped_by_you: "You stopped it.",
    new_mark: "new",
    new_one: "1 new",
    new_many: "{n} new",
    open_on_pc: "Open on the PC",
    editing: "Editing {d}",
    reading: "Reading {d}",
    searching: "Searching {d}",
    looking_up: "Looking up {d}",
    just_now: "now",
    minutes_ago: "{n} min ago",
    hours_ago: "{n} h ago",
    ready: "Done: ",
    ready_many: "{n} sessions done",
    and: " and ",
    more: "{n} more",
    close: "Close",
    phone: "Phone",
    games: "Games",
    installed: "{n} installed",
    on: "on",
    muted: "muted",
    connecting: "Connecting to the PC",
    connected: "PC connected",
    offline: "No connection to the PC",
    previous: "Previous",
    play_pause: "Play or pause",
    next: "Next",
    skies: ["clear", "partly cloudy", "cloudy", "fog", "drizzle", "rain", "snow", "storm"],
};

const PT: Text = Text {
    morning: "Bom dia",
    afternoon: "Boa tarde",
    evening: "Boa noite",
    nothing_playing: "Nada tocando",
    deck: "Deck",
    sessions: "Sessões",
    open_one: "1 aberta",
    open_many: "{n} abertas",
    no_sessions: "Nenhuma sessão aberta",
    working: "Trabalhando",
    done: "Pronta",
    interrupted: "Parada",
    stopped_by_you: "Você interrompeu.",
    new_mark: "nova",
    new_one: "1 nova",
    new_many: "{n} novas",
    open_on_pc: "Abrir no PC",
    editing: "Editando {d}",
    reading: "Lendo {d}",
    searching: "Procurando {d}",
    looking_up: "Pesquisando {d}",
    just_now: "agora",
    minutes_ago: "há {n} min",
    hours_ago: "há {n} h",
    ready: "Pronta: ",
    ready_many: "{n} sessões prontas",
    and: " e ",
    more: "mais {n}",
    close: "Fechar",
    phone: "Celular",
    games: "Jogos",
    installed: "{n} instalados",
    on: "ligado",
    muted: "mudo",
    connecting: "Conectando ao PC",
    connected: "PC conectado",
    offline: "Sem conexão com o PC",
    previous: "Anterior",
    play_pause: "Tocar ou pausar",
    next: "Próxima",
    skies: ["céu limpo", "parcialmente nublado", "nublado", "neblina", "garoa", "chuva", "neve", "tempestade"],
};

pub fn locale() -> &'static str {
    static LOCALE: OnceLock<String> = OnceLock::new();
    LOCALE.get_or_init(|| window().navigator().language().unwrap_or_else(|| "en".into()))
}

pub fn get() -> &'static Text {
    if locale().starts_with("pt") { &PT } else { &EN }
}

fn options(pairs: &[(&str, &str)]) -> JsValue {
    let object = Object::new();
    for (key, value) in pairs {
        let _ = Reflect::set(&object, &(*key).into(), &(*value).into());
    }
    object.into()
}

fn hour_minute(date: &Date) -> String {
    date.to_locale_time_string_with_options(locale(), &options(&[("hour", "2-digit"), ("minute", "2-digit")])).into()
}

pub fn time(now_ms: f64) -> String {
    hour_minute(&Date::new(&now_ms.into()))
}

pub fn date(now_ms: f64) -> String {
    let date = Date::new(&now_ms.into());
    let text: String = date.to_locale_date_string(locale(), &options(&[("weekday", "long"), ("day", "numeric"), ("month", "long")])).into();
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

pub fn hello(now_ms: f64) -> &'static str {
    match Date::new(&now_ms.into()).get_hours() {
        5..=11 => get().morning,
        12..=17 => get().afternoon,
        _ => get().evening,
    }
}

pub fn ago(now_ms: f64, updated_s: u64) -> String {
    let seconds = (now_ms / 1000.0) as i64 - updated_s as i64;
    let text = get();
    if seconds < 60 {
        text.just_now.to_owned()
    } else if seconds < 3600 {
        text.minutes_ago.replace("{n}", &(seconds / 60).to_string())
    } else {
        text.hours_ago.replace("{n}", &(seconds / 3600).to_string())
    }
}

pub fn open_count(count: usize) -> String {
    plural(get().open_one, get().open_many, count)
}

pub fn ready_count(count: usize) -> String {
    get().ready_many.replace("{n}", &count.to_string())
}

pub fn new_count(count: usize) -> String {
    plural(get().new_one, get().new_many, count)
}

pub fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}{}{last}", rest.join(", "), get().and),
    }
}

pub fn activity(tool: &str, detail: &str) -> String {
    let text = get();
    let template = match tool {
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => text.editing,
        "Read" => text.reading,
        "Grep" | "Glob" => text.searching,
        "WebSearch" | "WebFetch" => text.looking_up,
        _ if detail.is_empty() => return tool.to_owned(),
        _ => return detail.to_owned(),
    };
    template.replace("{d}", detail)
}

pub fn seconds(iso: &str) -> Option<u64> {
    let ms = Date::new(&iso.into()).get_time();
    (!ms.is_nan()).then(|| (ms / 1000.0) as u64)
}

pub fn more(count: usize) -> String {
    get().more.replace("{n}", &count.to_string())
}

fn plural(one: &str, many: &str, count: usize) -> String {
    if count == 1 { one.to_owned() } else { many.replace("{n}", &count.to_string()) }
}

pub fn sky(code: u8, is_day: bool) -> (&'static str, &'static str) {
    let (kind, icon) = match code {
        0 if is_day => (0, "sun"),
        0 => (0, "moon"),
        1 | 2 => (1, "cloud"),
        45 | 48 => (3, "cloud"),
        51..=57 => (4, "rain"),
        61..=67 | 80..=82 => (5, "rain"),
        71..=77 | 85 | 86 => (6, "cloud"),
        95..=99 => (7, "rain"),
        _ => (2, "cloud"),
    };
    (icon, get().skies[kind])
}
