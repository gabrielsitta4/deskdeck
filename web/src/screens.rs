use crate::deck::{digits, icon, quota, weather};
use crate::model::{Game, Look, Session, Status};
use crate::{Drag, SESSIONS, Ui, api, classes, text};
use leptos::prelude::*;

const GAME_STAGGER: usize = 16;

pub fn sessions(ui: Ui) -> impl IntoView {
    let list = Memo::new(move |_| ui.snapshot.with(|snapshot| snapshot.sessions.clone()));
    let words = text::get();
    view! {
        <div class="sessions">
            <div class="sessions__head">
                <b class="sessions__title">{words.sessions}</b>
                <span class="sessions__count">{move || text::open_count(list.with(Vec::len))}</span>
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
    let updated = item.updated;
    let summary = (item.status == Status::Done && !item.last_message.is_empty()).then_some(item.last_message);
    view! {
        <div class="session" style=format!("--n:{}", index + 1)>
            <span class=class><i class="status__dot"></i>{label}</span>
            <div class="session__title">{item.title}</div>
            <div class="session__meta">{item.project}" · "{move || text::ago(ui.now.get(), updated)}</div>
            {summary.map(|text| view! { <div class="session__text">{text}</div> })}
        </div>
    }
}

pub fn rest(ui: Ui) -> impl IntoView {
    let time = Memo::new(move |_| text::time(ui.now.get()));
    let date = Memo::new(move |_| text::date(ui.now.get()));
    let waiting = move || {
        let count = ui.waiting.get();
        (count > 0 && !ui.notice_on.get()).then(|| {
            view! {
                <span class="status status--done rest__ready">
                    <i class="status__dot"></i>
                    {text::ready_count(count)}
                    <button class="close rest__close" aria-label=text::get().close>{icon("close")}</button>
                </span>
            }
        })
    };
    view! {
        <section class="screen screen--rest">
            <div class="rest">
                <div>
                    <div class="rest__time">{digits(time)}</div>
                    <div class="rest__date">{date}</div>
                    {waiting}
                </div>
                <div class="rest__foot">
                    {weather(ui, "rest__weather")}
                    {quota(ui, "quota", true)}
                </div>
            </div>
        </section>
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
    let class = move || classes("toast", &[("is-on", ui.notice_on.get()), ("toast--rest", ui.resting.get()), ("is-timed", ui.notice_timed.get())]);
    let open = move |_| {
        ui.dismiss();
        ui.go(SESSIONS);
    };
    let shift = move || format!("--toast-y:{}px", if let Drag::Toast(y) = ui.drag.get() { y } else { 0.0 });
    view! {
        <div class=class style=shift role="status" on:click=open>
            <div class="toast__dot">{icon("check")}</div>
            {move || ui.notice.get().map(|done| view! {
                <div class="toast__text">
                    <b class="toast__title">{format!("{}{}", text::get().ready, done.title)}</b>
                    <span class="toast__summary">{done.summary}</span>
                </div>
            })}
            {move || {
                ui.notice_count.track();
                view! { <div class="toast__timer"></div> }
            }}
            <button class="close toast__close" aria-label=text::get().close>{icon("close")}</button>
        </div>
    }
}
