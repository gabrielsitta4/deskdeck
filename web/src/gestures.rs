use crate::{Drag, TABS, Ui, api};
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{Element, Event, OrientationLockType, PointerEvent};

const SLOP: f64 = 10.0;
const SWIPE: f64 = 80.0;
const SWIPE_SPEED: f64 = 0.5;
const MEDIA_SWIPE: f64 = 50.0;
const MEDIA_FOLLOW: f64 = 0.6;
const TOAST_SWIPE: f64 = 30.0;
const NOTICE_SWIPE: f64 = 90.0;
const EDGE_PULL: f64 = 0.3;
const VOLUME_SPAN: f64 = 200.0;
const PRESSABLE: &str = ".tile:not(.tile--ghost), .play, .media__btn, .rail__btn, .game, .session";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Tabs,
    Media,
    Toast,
    Volume,
    Notice(usize),
}

#[derive(Clone, Copy)]
struct Gesture {
    x: f64,
    y: f64,
    at: f64,
    kind: Kind,
    active: bool,
    dx: f64,
    dy: f64,
    from: f64,
}

#[derive(Clone, Copy, Default)]
struct Sending {
    busy: bool,
    next: Option<u8>,
}

#[derive(Clone, Copy)]
struct Touch {
    ui: Ui,
    gesture: StoredValue<Option<Gesture>>,
    swallow: StoredValue<bool>,
    sending: StoredValue<Sending>,
}

fn target(event: &PointerEvent) -> Option<Element> {
    event.target()?.dyn_into::<Element>().ok()
}

fn inside(element: &Option<Element>, selector: &str) -> bool {
    element.as_ref().and_then(|element| element.closest(selector).ok().flatten()).is_some()
}

fn pull(tab: usize, dx: f64) -> f64 {
    let edge = (dx > 0.0 && tab == 0) || (dx < 0.0 && tab + 1 == TABS);
    if edge { dx * EDGE_PULL } else { dx }
}

fn volume(gesture: Gesture) -> u8 {
    (gesture.from - gesture.dy / VOLUME_SPAN * 100.0).round().clamp(0.0, 100.0) as u8
}

fn clear_pressed() {
    let Ok(pressed) = document().query_selector_all(".is-pressed") else { return };
    for index in 0..pressed.length() {
        if let Some(element) = pressed.item(index).and_then(|node| node.dyn_into::<Element>().ok()) {
            let _ = element.class_list().remove_1("is-pressed");
        }
    }
}

fn fullscreen() {
    let document = document();
    if document.fullscreen_element().is_none()
        && let Some(root) = document.document_element()
    {
        let _ = root.request_fullscreen();
    }
}

fn lock_landscape() {
    if let Ok(screen) = window().screen() {
        let _ = screen.orientation().lock(OrientationLockType::Landscape);
    }
}

impl Touch {
    fn down(self, event: &PointerEvent) {
        self.swallow.set_value(false);
        self.ui.touch();
        let element = target(event);
        if self.ui.resting.get_untracked() {
            self.swallow.set_value(true);
            let card = element.as_ref().and_then(|element| element.closest(".notice").ok().flatten());
            match card.and_then(|card| card.get_attribute("data-index")?.parse().ok()) {
                Some(index) => self.start(event, Kind::Notice(index), 0.0),
                None => self.ui.wake(false),
            }
            return;
        }
        if !self.ui.games_open.get_untracked() {
            let from = self.ui.snapshot.with_untracked(|snapshot| snapshot.audio.as_ref().map(|levels| f64::from(levels.volume)));
            let kind = if inside(&element, ".toast") {
                Kind::Toast
            } else if inside(&element, ".media__top") && self.ui.player_count() > 1 {
                Kind::Media
            } else if from.is_some() && inside(&element, ".tile--volume") {
                Kind::Volume
            } else {
                Kind::Tabs
            };
            self.start(event, kind, from.unwrap_or_default());
        }
        if let Some(pressable) = element.and_then(|element| element.closest(PRESSABLE).ok().flatten()) {
            let _ = pressable.class_list().add_1("is-pressed");
        }
    }

    fn start(self, event: &PointerEvent, kind: Kind, from: f64) {
        let (x, y, at) = (event.client_x() as f64, event.client_y() as f64, event.time_stamp());
        self.gesture.set_value(Some(Gesture { x, y, at, kind, active: false, dx: 0.0, dy: 0.0, from }));
    }

    fn moved(self, event: &PointerEvent) {
        let Some(mut gesture) = self.gesture.get_value() else { return };
        let fit = self.ui.fit.get_untracked();
        gesture.dx = (event.client_x() as f64 - gesture.x) / fit;
        gesture.dy = (event.client_y() as f64 - gesture.y) / fit;
        if !gesture.active {
            let horizontal = gesture.dx.abs() > SLOP && gesture.dx.abs() > gesture.dy.abs();
            if gesture.kind == Kind::Volume && horizontal {
                gesture.kind = Kind::Tabs;
            }
            let started = match gesture.kind {
                Kind::Toast => gesture.dy < -SLOP,
                Kind::Volume => gesture.dy.abs() > SLOP,
                Kind::Tabs | Kind::Media | Kind::Notice(_) => horizontal,
            };
            if started {
                gesture.active = true;
                self.swallow.set_value(true);
                clear_pressed();
            }
        }
        if gesture.active {
            let drag = match gesture.kind {
                Kind::Tabs => Drag::Tabs(pull(self.ui.tab.get_untracked(), gesture.dx)),
                Kind::Media => Drag::Media(gesture.dx * MEDIA_FOLLOW),
                Kind::Toast => Drag::Toast(gesture.dy.min(0.0)),
                Kind::Volume => Drag::Volume(volume(gesture)),
                Kind::Notice(index) => Drag::Notice(index, gesture.dx),
            };
            if self.ui.drag.get_untracked() != drag {
                self.ui.drag.set(drag);
                if let Drag::Volume(level) = drag {
                    self.send_volume(level);
                }
            }
        }
        self.gesture.set_value(Some(gesture));
    }

    fn send_volume(self, level: u8) {
        let mut sending = self.sending.get_value();
        sending.next = Some(level);
        let idle = !sending.busy;
        sending.busy = true;
        self.sending.set_value(sending);
        if idle {
            let state = self.sending;
            spawn_local(async move {
                loop {
                    let mut sending = state.get_value();
                    let Some(level) = sending.next.take() else {
                        state.set_value(Sending::default());
                        break;
                    };
                    state.set_value(sending);
                    api::send(format!("/api/volume/{level}")).await;
                }
            });
        }
    }

    fn up(self, event: &PointerEvent) {
        fullscreen();
        self.release();
        let ended = self.gesture.get_value();
        self.gesture.set_value(None);
        if let Some(Gesture { kind: Kind::Notice(index), active: false, .. }) = ended {
            self.open_card(index);
        }
        let Some(gesture) = ended.filter(|gesture| gesture.active) else { return };
        let speed = gesture.dx / (event.time_stamp() - gesture.at).max(1.0);
        match gesture.kind {
            Kind::Tabs if gesture.dx < -SWIPE || speed < -SWIPE_SPEED => self.ui.step_tab(true),
            Kind::Tabs if gesture.dx > SWIPE || speed > SWIPE_SPEED => self.ui.step_tab(false),
            Kind::Media if gesture.dx.abs() > MEDIA_SWIPE => self.ui.step_player(if gesture.dx < 0.0 { 1 } else { -1 }),
            Kind::Toast if gesture.dy < -TOAST_SWIPE => self.ui.dismiss(),
            Kind::Notice(index) if gesture.dx.abs() > NOTICE_SWIPE => self.drop_card(index),
            Kind::Volume => self.ui.snapshot.update(|snapshot| {
                if let Some(levels) = snapshot.audio.as_mut() {
                    levels.volume = volume(gesture);
                    levels.muted = false;
                }
            }),
            _ => {}
        }
    }

    fn open_card(self, index: usize) {
        let session = untrack(|| self.ui.cards()).get(index).is_some_and(|card| card.session);
        self.ui.wake(session);
    }

    fn drop_card(self, index: usize) {
        if let Some(card) = untrack(|| self.ui.cards()).get(index) {
            self.ui.drop_card(card);
        }
    }

    fn release(self) {
        clear_pressed();
        if self.ui.drag.get_untracked() != Drag::Still {
            self.ui.drag.set(Drag::Still);
        }
    }
}

pub fn listen(ui: Ui) {
    let touch = Touch { ui, gesture: StoredValue::new(None), swallow: StoredValue::new(false), sending: StoredValue::new(Sending::default()) };
    let _ = window_event_listener(ev::pointerdown, move |event| touch.down(&event));
    let _ = window_event_listener(ev::pointermove, move |event| touch.moved(&event));
    let _ = window_event_listener(ev::pointerup, move |event| touch.up(&event));
    let _ = window_event_listener(ev::pointercancel, move |_| {
        touch.gesture.set_value(None);
        touch.release();
    });
    let swallow_click = Closure::<dyn Fn(Event)>::new(move |event: Event| {
        if touch.swallow.get_value() {
            touch.swallow.set_value(false);
            event.stop_propagation();
            event.prevent_default();
        }
    });
    let _ = window().add_event_listener_with_callback_and_bool("click", swallow_click.as_ref().unchecked_ref(), true);
    swallow_click.forget();
    let on_fullscreen = Closure::<dyn Fn()>::new(lock_landscape);
    let _ = document().add_event_listener_with_callback("fullscreenchange", on_fullscreen.as_ref().unchecked_ref());
    on_fullscreen.forget();
}
