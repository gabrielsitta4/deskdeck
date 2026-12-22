use crate::model::{Button, Indicator, Levels, Snapshot};
use crate::{Drag, SESSIONS, Ui, api, classes, current_player, icons, text};
use leptos::prelude::*;

const MIN_SLOTS: usize = 12;
const COLUMNS: usize = 4;
const COLUMNS_TALL: usize = 3;
const HIGH_QUOTA: u8 = 80;

pub fn icon(name: &str) -> impl IntoView + use<> {
    view! { <span class="ico" inner_html=icons::svg(name)></span> }
}

pub fn deck(ui: Ui) -> impl IntoView {
    view! {
        {link(ui)}
        {battery(ui)}
        <div class="side">
            {clock(ui)}
            {media(ui)}
        </div>
        {tiles(ui)}
    }
}

fn link(ui: Ui) -> impl IntoView {
    move || {
        let words = text::get();
        let (class, label) = match ui.online.get() {
            None => ("conn conn--sync", words.connecting),
            Some(true) => ("conn conn--ping", words.connected),
            Some(false) => ("conn conn--off", words.offline),
        };
        view! { <span class=class role="status" aria-label=label></span> }
    }
}

fn battery(ui: Ui) -> impl IntoView {
    move || ui.battery.get().map(|battery| view! { <span class="battery">{battery.plugged.then(|| icon("bolt"))}{format!("{}%", battery.level)}</span> })
}

pub fn digits(time: Memo<String>) -> impl IntoView {
    let chars = move || time.get().chars().enumerate().collect::<Vec<_>>();
    view! {
        <For
            each=chars
            key=|pair| *pair
            children=|(_, digit)| view! { <span class="digit">{digit.to_string()}</span> }
        />
    }
}

pub fn weather(ui: Ui, class: &'static str, with_city: bool) -> impl IntoView {
    let now = Memo::new(move |_| ui.snapshot.with(|snapshot| snapshot.weather.clone()));
    move || {
        now.get().map(|weather| {
            let (sky_icon, words) = text::sky(weather.code, weather.is_day);
            let label = if with_city { format!("{} {}°", weather.city, weather.temperature) } else { format!("{}° {words}", weather.temperature) };
            view! { <div class=class>{icon(sky_icon)}{label}</div> }
        })
    }
}

pub fn quota(ui: Ui, class: &'static str) -> impl IntoView {
    let percent = Memo::new(move |_| ui.snapshot.with(|snapshot| snapshot.weekly.as_ref().map(|weekly| weekly.percent)));
    move || {
        percent.get().map(|percent| {
            let class = classes(class, &[("quota--high", percent >= HIGH_QUOTA)]);
            view! { <div class=class on:click=move |_| ui.go(SESSIONS)>"Claude"<b class="quota__value">{format!("{percent}%")}</b></div> }
        })
    }
}

fn clock(ui: Ui) -> impl IntoView {
    let time = Memo::new(move |_| text::time(ui.now.get()));
    let date = Memo::new(move |_| text::date(ui.now.get()));
    let hello = Memo::new(move |_| text::hello(ui.now.get()));
    view! {
        <div class="clock">
            <div class="clock__hello">{hello}</div>
            <div class="clock__time">{digits(time)}</div>
            <div class="clock__date">{date}</div>
            <div class="clock__line">
                {weather(ui, "clock__weather", false)}
                {quota(ui, "quota")}
            </div>
        </div>
    }
}

fn media(ui: Ui) -> impl IntoView {
    let players = Memo::new(move |_| ui.snapshot.with(Snapshot::players));
    let at = Memo::new(move |_| players.with(|list| current_player(list, ui.player.get().as_deref())));
    let shown = Memo::new(move |_| players.with(|list| list.get(at.get()).map(|track| (track.player.clone(), track.app.clone(), track.title.clone(), track.artist.clone(), track.art.clone()))));
    let playing = Memo::new(move |_| players.with(|list| list.get(at.get()).is_some_and(|track| track.playing)));
    let count = Memo::new(move |_| players.with(Vec::len));
    let control = move |command: &'static str| {
        if let Some((player, ..)) = shown.get_untracked() {
            api::post(format!("/api/media/{}/{command}", api::segment(&player)));
        }
    };
    let words = text::get();
    let shift = move || format!("--media-x:{}px", if let Drag::Media(x) = ui.drag.get() { x } else { 0.0 });
    let top = move || {
        let class = if ui.slide.get_untracked() < 0 { "media__top media__top--prev" } else { "media__top media__top--next" };
        match shown.get() {
            Some((_, app, title, artist, art)) => view! {
                <div class=class style=shift>
                    <div class="art">{art.map(|source| view! { <img class="art__img" src=api::art(&source, &title) alt=""/> })}</div>
                    <div class="media__info">
                        <div class="media__title">{title}</div>
                        <div class="media__sub">{artist}</div>
                        <div class="media__app"><span class="eq"><i class="eq__bar"></i><i class="eq__bar"></i><i class="eq__bar"></i></span>{app}</div>
                    </div>
                </div>
            }
            .into_any(),
            None => view! {
                <div class="media__top" style=shift>
                    <div class="art"></div>
                    <div class="media__info"><div class="media__title">{words.nothing_playing}</div></div>
                </div>
            }
            .into_any(),
        }
    };
    let pager = move || {
        let (total, current) = (count.get(), at.get());
        (total > 1).then(|| {
            let dots = (0..total).map(|index| view! { <i class=if index == current { "pager__dot pager__dot--on" } else { "pager__dot" }></i> }).collect_view();
            view! { <div class="pager" on:click=move |_| ui.step_player(if current + 1 < total { 1 } else { -(current as i32) })>{dots}</div> }
        })
    };
    view! {
        <div class=move || classes("media", &[("is-playing", playing.get()), ("is-empty", shown.with(Option::is_none))])>
            {top}
            <div class="media__ctl">
                <div class="media__btns">
                    <button class="media__btn" aria-label=words.previous on:click=move |_| { ui.slide.set(-1); control("previous") }>{icon("prev")}</button>
                    <button class="play" aria-label=words.play_pause on:click=move |_| control("play_pause")>
                        {move || view! { <span class="ico ico--pop" inner_html=icons::svg(if playing.get() { "pause" } else { "play" })></span> }}
                    </button>
                    <button class="media__btn" aria-label=words.next on:click=move |_| { ui.slide.set(1); control("next") }>{icon("next")}</button>
                </div>
                {pager}
            </div>
        </div>
    }
}

fn tiles(ui: Ui) -> impl IntoView {
    let page = Memo::new(move |_| {
        let id = ui.page.get();
        ui.pages.with(|pages| pages.iter().find(|page| page.id == id).cloned())
    });
    let dragged = Memo::new(move |_| match ui.drag.get() {
        Drag::Volume(volume) => Some(volume),
        _ => None,
    });
    let audio = Memo::new(move |_| {
        let levels = ui.snapshot.with(|snapshot| snapshot.audio.clone());
        match dragged.get() {
            Some(volume) => levels.map(|levels| Levels { volume, ..levels }),
            None => levels,
        }
    });
    view! {
        <div class="tiles">
            {move || {
                page.get().map(|page| {
                    let columns = if ui.portrait.get() { COLUMNS_TALL } else { COLUMNS };
                    let slots = page.buttons.len().max(MIN_SLOTS).next_multiple_of(columns);
                    (0..slots)
                        .map(|index| match page.buttons.get(index) {
                            Some(button) => tile(ui, audio, page.id.clone(), index, button.clone()).into_any(),
                            None => view! { <div class="tile tile--ghost" style=format!("--n:{}", index + 1)></div> }.into_any(),
                        })
                        .collect_view()
                })
            }}
        </div>
    }
}

fn tile(ui: Ui, audio: Memo<Option<Levels>>, page: String, index: usize, button: Button) -> impl IntoView {
    let Button { label, icon: base_icon, app, page: target, games, shows } = button;
    let shown_icon = Memo::new(move |_| match shows {
        Some(shows) => audio.with(|levels| indicator_icon(shows, levels.as_ref(), &base_icon)),
        None => base_icon.clone(),
    });
    let value = Memo::new(move |_| shows.and_then(|shows| audio.with(|levels| indicator_value(shows, levels.as_ref()?))));
    let alert = Memo::new(move |_| shows == Some(Indicator::Mic) && audio.with(|levels| levels.as_ref().is_some_and(|levels| levels.mic_muted)));
    let press = move |_| match &target {
        _ if games => ui.open_games(),
        Some(id) => ui.open_page(id.clone()),
        None => api::post(format!("/api/press/{}/{index}", api::segment(&page))),
    };
    let broken = RwSignal::new(false);
    let volume_tile = shows == Some(Indicator::Volume);
    let style = move || match volume_tile.then(|| audio.with(|levels| levels.as_ref().map(|levels| levels.volume))).flatten() {
        Some(volume) => format!("--n:{};--level:{volume}%", index + 1),
        None => format!("--n:{}", index + 1),
    };
    view! {
        <button class=move || classes("tile", &[("tile--alert", alert.get()), ("tile--volume", volume_tile)]) style=style on:click=press>
            {move || match app.as_deref().filter(|_| !broken.get()) {
                Some(id) => view! { <img class="tile__app" src=api::app_icon(id) alt="" on:error=move |_| broken.set(true)/> }.into_any(),
                None => view! { <span class="ico ico--pop" inner_html=icons::svg(&shown_icon.get())></span> }.into_any(),
            }}
            <div>
                <div class="tile__label">{label}</div>
                {move || value.get().map(|value| view! { <div class="tile__value">{value}</div> })}
            </div>
        </button>
    }
}

fn indicator_icon(shows: Indicator, audio: Option<&Levels>, base: &str) -> String {
    match (shows, audio) {
        (Indicator::Mic, Some(levels)) if levels.mic_muted => "micoff".into(),
        (Indicator::Volume, Some(levels)) if levels.muted => "mute".into(),
        (Indicator::Output, Some(Levels { output: Some(output), .. })) => output.icon.clone(),
        _ => base.to_owned(),
    }
}

fn indicator_value(shows: Indicator, levels: &Levels) -> Option<String> {
    let words = text::get();
    Some(match shows {
        Indicator::Mic if levels.mic_muted => words.muted.to_owned(),
        Indicator::Mic => words.on.to_owned(),
        Indicator::Volume if levels.muted => words.muted.to_owned(),
        Indicator::Volume => format!("{}%", levels.volume),
        Indicator::Output => levels.output.as_ref()?.label.clone(),
    })
}
