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
const CARD_LIFE: Duration = Duration::from_secs(30 * 60);
const ALERT_GAP: Duration = Duration::from_secs(30);
const ENTER: Duration = Duration::from_millis(900);
const CLOCK_EVERY: Duration = Duration::from_secs(1);
const DRIFT_EVERY: Duration = Duration::from_secs(60);
const DRIFT_X: f64 = 8.0;
const DRIFT_Y: f64 = 6.0;
const STAGE_W: f64 = 894.0;
const STAGE_H: f64 = 393.0;
const PORTRAIT_W: f64 = 393.0;
const NIGHT_FROM: u32 = 22;
const NIGHT_UNTIL: u32 = 7;

#[derive(Clone, Copy, PartialEq)]
pub enum Drag {
    Still,
    Tabs(f64),
    Media(f64),
    Toast(f64),
    Volume(u8),
    Notice(usize, f64),
}

#[derive(Clone, PartialEq)]
pub struct Card {
    pub key: String,
    pub title: String,
    pub text: String,
    pub at: u64,
    pub session: bool,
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
    pub notices: RwSignal<Vec<Finished>>,
    pub notice_on: RwSignal<bool>,
    pub notice_count: RwSignal<u32>,
    pub seen_at: RwSignal<f64>,
    pub cleared: RwSignal<Vec<String>>,
    pub player: RwSignal<Option<String>>,
    pub slide: RwSignal<i32>,
    pub drag: RwSignal<Drag>,
    pub now: RwSignal<f64>,
    pub fit: RwSignal<f64>,
    pub portrait: RwSignal<bool>,
    pub stage: RwSignal<(f64, f64)>,
    pub drift: RwSignal<(f64, f64)>,
    pub games: RwSignal<Vec<Game>>,
    pub games_open: RwSignal<bool>,
    pub battery: RwSignal<Option<api::Battery>>,
    idle_timer: Timer,
    bar_timer: Timer,
    notice_timer: Timer,
    last_alert: StoredValue<f64>,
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
            notices: RwSignal::new(Vec::new()),
            notice_on: RwSignal::new(false),
            notice_count: RwSignal::new(0),
            seen_at: RwSignal::new(js_sys::Date::now()),
            cleared: RwSignal::new(Vec::new()),
            player: RwSignal::new(None),
            slide: RwSignal::new(1),
            drag: RwSignal::new(Drag::Still),
            now: RwSignal::new(js_sys::Date::now()),
            fit: RwSignal::new(1.0),
            portrait: RwSignal::new(false),
            stage: RwSignal::new((STAGE_W, STAGE_H)),
            drift: RwSignal::new((0.0, 0.0)),
            games: RwSignal::new(Vec::new()),
            games_open: RwSignal::new(false),
            battery: RwSignal::new(None),
            idle_timer: StoredValue::new(None),
            bar_timer: StoredValue::new(None),
            notice_timer: StoredValue::new(None),
            last_alert: StoredValue::new(f64::MIN),
            enter_timer: StoredValue::new(None),
        }
    }

    pub fn go(self, tab: usize) {
        let from = self.tab.get_untracked();
        if from == tab {
            return;
        }
        self.tab.set(tab);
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
        self.dismiss();
        self.resting.set(true);
    }

    pub fn seen(self) {
        self.seen_at.set(js_sys::Date::now());
        if self.cleared.with_untracked(|keys| !keys.is_empty()) {
            self.cleared.set(Vec::new());
        }
    }

    pub fn wake(self, to_sessions: bool) {
        self.resting.set(false);
        self.seen();
        if to_sessions {
            self.go(SESSIONS);
        }
        self.enter(self.tab.get_untracked());
    }

    fn notify(self, done: Finished) {
        let now = js_sys::Date::now();
        if now - self.last_alert.get_value() >= ALERT_GAP.as_millis() as f64 {
            api::alert_app(&done.title);
            self.last_alert.set_value(now);
        }
        if self.resting.get_untracked() {
            return;
        }
        if self.notice_on.get_untracked() {
            self.notices.update(|list| {
                list.retain(|old| old.id != done.id);
                list.insert(0, done);
            });
        } else {
            self.notices.set(vec![done]);
            self.notice_on.set(true);
        }
        self.notice_count.update(|count| *count += 1);
        restart(self.notice_timer, NOTICE, move || self.dismiss());
    }

    pub fn dismiss(self) {
        stop(self.notice_timer);
        self.notice_on.set(false);
    }

    pub fn cards(self) -> Vec<Card> {
        let seen = (self.seen_at.get() / 1000.0) as u64;
        let mut cards = Vec::new();
        self.cleared.with(|cleared| {
            self.snapshot.with(|snapshot| {
                let ready: Vec<_> = snapshot.sessions.iter().filter(|session| session.unseen).collect();
                let at = ready.iter().map(|session| session.updated).max().unwrap_or_default();
                match ready.as_slice() {
                    [] => {}
                    [one] => cards.push(Card { key: String::new(), title: one.title.clone(), text: one.summary.clone(), at, session: true }),
                    many => {
                        let titles: Vec<String> = many.iter().map(|session| session.title.clone()).collect();
                        cards.push(Card { key: String::new(), title: text::ready_count(many.len()), text: text::list(&titles), at, session: true });
                    }
                }
                let fresh = snapshot.notices.iter().filter(|notice| notice.at >= seen && !cleared.contains(&notice.key));
                cards.extend(fresh.map(|notice| Card { key: notice.key.clone(), title: notice.title.clone(), text: notice.body.clone(), at: notice.at, session: false }));
            })
        });
        cards.sort_by_key(|card| std::cmp::Reverse(card.at));
        cards
    }

    fn expire_cards(self) {
        let now = (js_sys::Date::now() / 1000.0) as u64;
        for card in untrack(|| self.cards()).iter().filter(|card| now.saturating_sub(card.at) > CARD_LIFE.as_secs()) {
            self.drop_card(card);
        }
    }

    pub fn drop_card(self, card: &Card) {
        if card.session {
            self.mark_seen(None);
            api::post("/api/seen".to_owned());
        } else {
            self.cleared.update(|keys| keys.push(card.key.clone()));
            api::post(format!("/api/dismiss/{}", api::segment(&card.key)));
        }
    }

    pub fn open_session(self, id: &str) {
        self.mark_seen(Some(id));
        api::post(format!("/api/open/{}", api::segment(id)));
    }

    fn mark_seen(self, id: Option<&str>) {
        self.snapshot.update(|snapshot| {
            for session in snapshot.sessions.iter_mut().filter(|session| id.is_none_or(|id| id == session.id)) {
                session.unseen = false;
            }
        });
    }
}

fn fit(ui: Ui) {
    let size = |value: Result<wasm_bindgen::JsValue, _>| value.ok().and_then(|v| v.as_f64()).unwrap_or(1.0);
    let window = window();
    let (width, height) = (size(window.inner_width()), size(window.inner_height()));
    let portrait = height > width;
    let fit = if portrait { width / PORTRAIT_W } else { (width / STAGE_W).min(height / STAGE_H) };
    ui.fit.set(fit);
    ui.portrait.set(portrait);
    ui.stage.set(if portrait { (PORTRAIT_W, height / fit) } else { (STAGE_W, STAGE_H) });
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
    let _ = set_interval_with_handle(
        move || {
            ui.now.set(js_sys::Date::now());
            ui.expire_cards();
        },
        CLOCK_EVERY,
    );
    api::watch_battery(ui);
    let dim = Memo::new(move |_| {
        let hour = js_sys::Date::new(&ui.now.get().into()).get_hours();
        ui.resting.get() && (hour >= NIGHT_FROM || hour < NIGHT_UNTIL)
    });
    Effect::new(move |_| api::dim_screen(dim.get()));
    let random = || js_sys::Math::random() * 2.0 - 1.0;
    let _ = set_interval_with_handle(move || ui.drift.set((random() * DRIFT_X, random() * DRIFT_Y)), DRIFT_EVERY);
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
                ("is-portrait", ui.portrait.get()),
                ("is-bar-hidden", resting || !ui.bar.get()),
                ("is-dragging-tabs", matches!(drag, Drag::Tabs(_))),
                ("is-dragging-media", matches!(drag, Drag::Media(_))),
                ("is-dragging-toast", matches!(drag, Drag::Toast(_))),
                ("is-dragging-notice", matches!(drag, Drag::Notice(..))),
            ],
        )
    };
    let stage_style = move || {
        let (dx, dy) = ui.drift.get();
        let (width, height) = ui.stage.get();
        format!("--fit:{};--stage-w:{width}px;--stage-h:{height}px;--dx:{dx}px;--dy:{dy}px", ui.fit.get())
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
