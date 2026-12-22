use crate::deck::{digits, icon, quota, weather};
use crate::model::{Game, Look, Session, Status};
use crate::{Card, Drag, SESSIONS, Ui, api, classes, text};
use leptos::prelude::*;

const GAME_STAGGER: usize = 16;
const CARDS: usize = 2;
const CARDS_TALL: usize = 3;
const CARD_FADE: f64 = 200.0;
const LOW_BATTERY: u8 = 20;

fn rank(item: &Session) -> u8 {
    match item.status {
        _ if item.unseen => 0,
        Status::Working => 1,
        Status::Done => 2,
        Status::Interrupted => 3,
    }
}

pub fn sessions(ui: Ui) -> impl IntoView {
    let list = Memo::new(move |_| {
        let mut items = ui.snapshot.with(|snapshot| snapshot.sessions.clone());
        items.sort_by_key(|item| (rank(item), std::cmp::Reverse(item.updated)));
        items
    });
    let unseen = Memo::new(move |_| list.with(|items| items.iter().filter(|item| item.unseen).count()));
    let words = text::get();
    view! {
        <div class="sessions">
            <div class="sessions__head">
                <b class="sessions__title">{words.sessions}</b>
                <span class="sessions__count">
                    {move || text::open_count(list.with(Vec::len))}
                    {move || (unseen.get() > 0).then(|| view! { " · "<b class="sessions__new">{text::new_count(unseen.get())}</b> })}
                </span>
            </div>
            {move || {
                let items = list.get();
                if items.is_empty() {
                    view! { <p class="sessions__empty">{words.no_sessions}</p> }.into_any()
                } else {
                    let cards = items.into_iter().enumerate().map(|(index, item)| session(ui, index, item)).collect_view();
                    view! { <div class="sessions__grid">{cards}</div> }.into_any()
                }
            }}
        </div>
    }
}

fn session(ui: Ui, index: usize, item: Session) -> impl IntoView {
    let words = text::get();
    let (class, label) = match item.status {
        Status::Working => ("status status--work", words.working),
        Status::Done => ("status status--done", words.done),
        Status::Interrupted => ("status status--stop", words.interrupted),
    };
    let Session { id, title, status, summary, updated, since, activity, unseen } = item;
    let started = match status {
        Status::Working => since.as_deref().and_then(text::seconds).unwrap_or(updated),
        Status::Done | Status::Interrupted => updated,
    };
    let line = match status {
        Status::Done => (!summary.is_empty()).then_some(summary),
        Status::Working => activity.map(|activity| text::activity(&activity.tool, &activity.detail)),
        Status::Interrupted => Some(words.stopped_by_you.to_owned()),
    };
    let working = status == Status::Working;
    let corner = if unseen {
        view! { <span class="session__new"><i class="status__dot"></i>{words.new_mark}</span> }.into_any()
    } else {
        view! { <span class="session__open">{icon("open")}</span> }.into_any()
    };
    view! {
        <button class=classes("session", &[("session--new", unseen)]) style=format!("--n:{}", index + 1) aria-label=words.open_on_pc on:click=move |_| ui.open_session(&id)>
            <span class="session__top">
                <span class=class><i class="status__dot"></i>{label}</span>
                <span class="session__when">{move || text::ago(ui.now.get(), started)}</span>
                {corner}
            </span>
            <span class="session__title">{title}</span>
            {line.map(|line| view! { <span class="session__text">{working.then(|| icon("terminal"))}<span class="session__line">{line}</span></span> })}
        </button>
    }
}

pub fn rest(ui: Ui) -> impl IntoView {
    let time = Memo::new(move |_| text::time(ui.now.get()));
    let date = Memo::new(move |_| text::date(ui.now.get()));
    let hello = Memo::new(move |_| text::hello(ui.now.get()));
    let cards = Memo::new(move |_| ui.cards());
    let list = move || {
        let limit = if ui.portrait.get() { CARDS_TALL } else { CARDS };
        let all = cards.get();
        let hidden = all.len().saturating_sub(limit);
        (!all.is_empty()).then(|| {
            let shown = all.into_iter().take(limit).enumerate().map(|(index, card)| notice(ui, index, card)).collect_view();
            view! {
                <div class="notices">
                    {shown}
                    {(hidden > 0).then(|| view! { <div class="notices__more">{text::more(hidden)}</div> })}
                </div>
            }
        })
    };
    view! {
        <section class="screen screen--rest">
            <div class="rest__top">
                {weather(ui, "rest__weather", true)}
                <div class="rest__status">
                    {phone(ui)}
                    {quota(ui, "quota rest__quota")}
                </div>
            </div>
            <div class="rest">
                <div class="rest__hello">{hello}</div>
                <div class="rest__time">{digits(time)}</div>
                <div class="rest__date">{date}</div>
                {list}
            </div>
        </section>
    }
}

fn phone(ui: Ui) -> impl IntoView {
    move || {
        ui.battery.get().map(|battery| {
            let class = classes("rest__phone", &[("rest__phone--low", !battery.plugged && battery.level <= LOW_BATTERY)]);
            view! { <div class=class>{battery.plugged.then(|| icon("bolt"))}{text::get().phone}<b class="quota__value">{format!("{}%", battery.level)}</b></div> }
        })
    }
}

fn notice(ui: Ui, index: usize, card: Card) -> impl IntoView {
    let style = move || match ui.drag.get() {
        Drag::Notice(at, x) if at == index => format!("--swipe:{x}px;--fade:{}", (1.0 - x.abs() / CARD_FADE).max(0.0)),
        _ => String::new(),
    };
    let mark = if card.session {
        view! { <span class="notice__mark notice__mark--done">{icon("check")}</span> }
    } else {
        view! { <span class="notice__mark">{icon("bubble")}</span> }
    };
    let at = card.at;
    view! {
        <div class="notice" data-index=index style=style>
            {mark}
            <div class="notice__text">
                <b class="notice__title">{card.title}</b>
                <span class="notice__sub">{card.text}</span>
            </div>
            <span class="notice__when">{move || text::ago(ui.now.get(), at)}</span>
        </div>
    }
}

pub fn rail(ui: Ui) -> impl IntoView {
    let words = text::get();
    let tabs = [("grid", words.deck), ("bubble", words.sessions)];
    let buttons = tabs
        .into_iter()
        .enumerate()
        .map(|(index, (name, label))| {
            view! {
                <button class=move || classes("rail__btn", &[("rail__btn--on", ui.tab.get() == index)]) aria-label=label on:click=move |_| ui.go(index)>
                    {icon(name)}
                </button>
            }
        })
        .collect_view();
    view! { <nav class="rail">{buttons}</nav> }
}

pub fn games(ui: Ui) -> impl IntoView {
    let words = text::get();
    let count = move || words.installed.replace("{n}", &ui.games.with(Vec::len).to_string());
    let list = move || ui.games.get().into_iter().enumerate().collect::<Vec<_>>();
    let grid = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if ui.games_open.get()
            && let Some(grid) = grid.get_untracked()
        {
            grid.set_scroll_top(0);
        }
    });
    view! {
        <div class=move || classes("sheet", &[("is-open", ui.games_open.get())]) role="dialog" aria-label=words.games>
            <div class="sheet__scrim" on:click=move |_| ui.close_games()></div>
            <div class="sheet__panel">
                <div class="sheet__head">
                    <b class="sheet__title">{words.games}</b>
                    <span class="sheet__count">{count}</span>
                    <button class="close" aria-label=words.close on:click=move |_| ui.close_games()>{icon("close")}</button>
                </div>
                <div class="games" node_ref=grid>
                    <For each=list key=|(_, game)| game.id.clone() let((index, game))>
                        {game_card(ui, index, game)}
                    </For>
                </div>
            </div>
        </div>
    }
}

fn game_card(ui: Ui, index: usize, game: Game) -> impl IntoView {
    let Game { id, name, look } = game;
    let cover = api::cover(&id);
    let style = format!("--n:{}", index.min(GAME_STAGGER));
    let play = move |_| ui.play(&id);
    match look {
        Look::Poster => view! { <button class="game" style=style aria-label=name.clone() on:click=play><img class="game__art" src=cover alt=""/></button> }.into_any(),
        Look::Icon => view! { <button class="game game--app" style=style on:click=play><img class="game__icon" src=cover alt=""/>{name}</button> }.into_any(),
        Look::Name => view! { <button class="game game--app" style=style on:click=play>{name}</button> }.into_any(),
    }
}

pub fn toast(ui: Ui) -> impl IntoView {
    let class = move || classes("toast", &[("is-on", ui.notice_on.get())]);
    let open = move |_| {
        ui.dismiss();
        ui.go(SESSIONS);
    };
    let shift = move || format!("--toast-y:{}px", if let Drag::Toast(y) = ui.drag.get() { y } else { 0.0 });
    view! {
        <div class=class style=shift role="status" on:click=open>
            <div class="toast__dot">{icon("check")}</div>
            {move || ui.notices.with(|list| {
                let (title, summary) = match list.as_slice() {
                    [] => return None,
                    [done] => (format!("{}{}", text::get().ready, done.title), done.summary.clone()),
                    many => (text::ready_count(many.len()), text::list(&many.iter().map(|done| done.title.clone()).collect::<Vec<_>>())),
                };
                Some(view! {
                    <div class="toast__text">
                        <b class="toast__title">{title}</b>
                        <span class="toast__summary">{summary}</span>
                    </div>
                })
            })}
            {move || {
                ui.notice_count.track();
                view! { <div class="toast__timer"></div> }
            }}
        </div>
    }
}
