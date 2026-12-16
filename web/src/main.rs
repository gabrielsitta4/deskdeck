mod api;
mod deck;
mod gestures;
mod icons;
mod model;
mod screens;
mod text;

use leptos::prelude::*;
use model::{Deck, Finished, Game, Page, Snapshot, Track};
use std::time::Duration;

pub const TABS: usize = 2;
pub const DECK: usize = 0;
pub const SESSIONS: usize = 1;
const IDLE: Duration = Duration::from_secs(120);
const BAR: Duration = Duration::from_secs(4);
const NOTICE: Duration = Duration::from_secs(6);
const REST_NOTICE: Duration = Duration::from_secs(60);
const ENTER: Duration = Duration::from_millis(900);
const READY: Duration = Duration::from_millis(150);
const CLOCK_EVERY: Duration = Duration::from_secs(1);
const DRIFT_EVERY: Duration = Duration::from_secs(60);
const DRIFT_X: f64 = 8.0;
const DRIFT_Y: f64 = 6.0;
const STAGE_W: f64 = 894.0;
const STAGE_H: f64 = 393.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    Still,
    Tabs(f64),
    Media(f64),
    Toast(f64),
    Volume(u8),
}

type Timer = StoredValue<Option<TimeoutHandle>>;

#[derive(Clone, Copy)]
pub struct Ui {
    pub snapshot: RwSignal<Snapshot>,
    pub pages: RwSignal<Vec<Page>>,
    pub page: RwSignal<String>,
    pub tab: RwSignal<usize>,
    pub entering: RwSignal<Option<usize>>,
    pub resting: RwSignal<bool>,
    pub bar: RwSignal<bool>,
    pub online: RwSignal<Option<bool>>,
    pub notice: RwSignal<Option<Finished>>,
    pub notice_on: RwSignal<bool>,
    pub notice_timed: RwSignal<bool>,
    pub notice_count: RwSignal<u32>,
    pub waiting: RwSignal<usize>,
    pub player: RwSignal<Option<String>>,
    pub slide: RwSignal<i32>,
    pub drag: RwSignal<Drag>,
    pub now: RwSignal<f64>,
    pub fit: RwSignal<f64>,
    pub drift: RwSignal<(f64, f64)>,
    pub ready: RwSignal<bool>,
    pub games: RwSignal<Vec<Game>>,
    pub games_open: RwSignal<bool>,
    pub battery: RwSignal<Option<api::Battery>>,
    idle_timer: Timer,
    bar_timer: Timer,
    notice_timer: Timer,
    enter_timer: Timer,
}

fn restart(timer: Timer, after: Duration, run: impl FnOnce() + 'static) {
    stop(timer);
    timer.set_value(set_timeout_with_handle(run, after).ok());
}

fn stop(timer: Timer) {
    if let Some(handle) = timer.get_value() {
        handle.clear();
    }
}

pub fn classes(base: &str, modifiers: &[(&str, bool)]) -> String {
    modifiers.iter().filter(|(_, on)| *on).fold(base.to_owned(), |mut all, (name, _)| {
        all.push(' ');
        all.push_str(name);
        all
    })
}

pub fn current_player(players: &[Track], chosen: Option<&str>) -> usize {
    players.iter().position(|track| Some(track.player.as_str()) == chosen).unwrap_or(0)
}

impl Ui {
    fn new() -> Self {
        Self {
            snapshot: RwSignal::new(Snapshot::default()),
            pages: RwSignal::new(Vec::new()),
            page: RwSignal::new(String::new()),
            tab: RwSignal::new(DECK),
            entering: RwSignal::new(None),
            resting: RwSignal::new(false),
            bar: RwSignal::new(true),
            online: RwSignal::new(None),
            notice: RwSignal::new(None),
            notice_on: RwSignal::new(false),
            notice_timed: RwSignal::new(false),
            notice_count: RwSignal::new(0),
            waiting: RwSignal::new(0),
            player: RwSignal::new(None),
            slide: RwSignal::new(1),
            drag: RwSignal::new(Drag::Still),
            now: RwSignal::new(js_sys::Date::now()),
            fit: RwSignal::new(1.0),
            drift: RwSignal::new((0.0, 0.0)),
            ready: RwSignal::new(false),
            games: RwSignal::new(Vec::new()),
            games_open: RwSignal::new(false),
            battery: RwSignal::new(None),
            idle_timer: StoredValue::new(None),
            bar_timer: StoredValue::new(None),
            notice_timer: StoredValue::new(None),
            enter_timer: StoredValue::new(None),
        }
    }

    pub fn go(self, tab: usize) {
        let from = self.tab.get_untracked();
        if from == tab {
            return;
        }
        self.tab.set(tab);
        self.enter(tab);
    }

    pub fn step_tab(self, forward: bool) {
        let tab = self.tab.get_untracked();
        self.go(if forward { (tab + 1).min(TABS - 1) } else { tab.saturating_sub(1) });
    }

    pub fn enter(self, tab: usize) {
        self.entering.set(Some(tab));
        restart(self.enter_timer, ENTER, move || self.entering.set(None));
    }

    pub fn open_games(self) {
        api::load_games(self);
        self.games_open.set(true);
    }

    pub fn close_games(self) {
        self.games_open.set(false);
    }

    pub fn play(self, id: &str) {
        api::post(format!("/api/game/{}", api::segment(id)));
        self.close_games();
    }

    pub fn open_page(self, id: String) {
        self.page.set(id);
        self.enter(DECK);
    }

    fn load_deck(self, Deck { pages }: Deck) {
        let first_load = self.pages.with_untracked(Vec::is_empty);
        let current = self.page.get_untracked();
        if !pages.iter().any(|page| page.id == current) {
            self.page.set(pages.first().map(|page| page.id.clone()).unwrap_or_default());
        }
        self.pages.set(pages);
        if first_load {
            self.enter(DECK);
        }
    }

    pub fn player_count(self) -> usize {
        self.snapshot.with_untracked(|snapshot| snapshot.players().len())
    }

    pub fn step_player(self, step: i32) {
        let players = self.snapshot.with_untracked(Snapshot::players);
        let at = current_player(&players, self.player.get_untracked().as_deref()) as i32 + step;
        if let Some(track) = usize::try_from(at).ok().and_then(|at| players.get(at)) {
            self.slide.set(step);
            self.player.set(Some(track.player.clone()));
        }
    }

    pub fn touch(self) {
        restart(self.idle_timer, IDLE, move || self.rest());
        if !self.resting.get_untracked() {
            self.seen();
        }
        if !self.bar.get_untracked() {
            self.bar.set(true);
        }
        restart(self.bar_timer, BAR, move || self.bar.set(false));
    }

    fn rest(self) {
        self.close_games();
        self.resting.set(true);
        if self.notice_on.get_untracked() {
            self.arm_notice();
        }
    }

    pub fn seen(self) {
        if self.waiting.get_untracked() > 0 {
            self.waiting.set(0);
        }
    }

    pub fn wake(self, to_sessions: bool) {
        self.resting.set(false);
        self.seen();
        if to_sessions {
            self.go(SESSIONS);
        }
        self.enter(self.tab.get_untracked());
        if self.notice_on.get_untracked() {
            self.arm_notice();
        }
    }

    fn notify(self, done: Finished) {
        api::alert_app(&done.title);
        self.notice.set(Some(done));
        self.notice_on.set(true);
        self.notice_count.update(|count| *count += 1);
        self.waiting.update(|count| *count += 1);
        self.arm_notice();
    }

    fn arm_notice(self) {
        let resting = self.resting.get_untracked();
        self.notice_timed.set(!resting);
        if resting {
            restart(self.notice_timer, REST_NOTICE, move || self.notice_on.set(false));
        } else {
            restart(self.notice_timer, NOTICE, move || self.dismiss());
        }
    }

    pub fn dismiss(self) {
        stop(self.notice_timer);
        self.notice_on.set(false);
        self.notice_timed.set(false);
    }
}

fn fit(ui: Ui) {
    let size = |value: Result<wasm_bindgen::JsValue, _>| value.ok().and_then(|v| v.as_f64()).unwrap_or(1.0);
    let window = window();
    ui.fit.set((size(window.inner_width()) / STAGE_W).min(size(window.inner_height()) / STAGE_H));
}

fn start(ui: Ui) {
    if let Some(root) = document().document_element() {
        let _ = root.set_attribute("lang", text::locale());
    }
    fit(ui);
    let _ = window_event_listener(leptos::ev::resize, move |_| fit(ui));
    api::connect(ui);
    api::watch_link(ui);
    gestures::listen(ui);
    api::expose("deskdeckTouch", move || ui.touch());
    let _ = set_interval_with_handle(move || ui.now.set(js_sys::Date::now()), CLOCK_EVERY);
    api::watch_battery(ui);
    let random = || js_sys::Math::random() * 2.0 - 1.0;
    let _ = set_interval_with_handle(move || ui.drift.set((random() * DRIFT_X, random() * DRIFT_Y)), DRIFT_EVERY);
    set_timeout(move || ui.ready.set(true), READY);
    ui.touch();
}

fn app(ui: Ui) -> impl IntoView {
    let stage_class = move || {
        let drag = ui.drag.get();
        let resting = ui.resting.get();
        classes(
            "stage",
            &[
                ("is-resting", resting),
                ("is-bar-hidden", resting || !ui.bar.get()),
                ("is-ready", ui.ready.get()),
                ("is-dragging-tabs", matches!(drag, Drag::Tabs(_))),
                ("is-dragging-media", matches!(drag, Drag::Media(_))),
                ("is-dragging-toast", matches!(drag, Drag::Toast(_))),
            ],
        )
    };
    let stage_style = move || {
        let (dx, dy) = ui.drift.get();
        format!("--fit:{};--dx:{dx}px;--dy:{dy}px", ui.fit.get())
    };
    view! {
        <main class=stage_class style=stage_style>
            <div class="track">
                {screen(ui, DECK, deck::deck(ui).into_any())}
                {screen(ui, SESSIONS, screens::sessions(ui).into_any())}
            </div>
            {screens::rest(ui)}
            {screens::rail(ui)}
            {screens::games(ui)}
            {screens::toast(ui)}
        </main>
    }
}

fn screen(ui: Ui, index: usize, content: AnyView) -> impl IntoView {
    let class = move || classes("screen", &[("is-entering", ui.entering.get() == Some(index))]);
    let style = move || {
        let drag = if let Drag::Tabs(x) = ui.drag.get() { x } else { 0.0 };
        format!("--pos:{};--drag:{drag}px", index as i32 - ui.tab.get() as i32)
    };
    view! { <section class=class style=style>{content}</section> }
}

fn main() {
    leptos::mount::mount_to_body(|| {
        let ui = Ui::new();
        start(ui);
        app(ui)
    });
}
