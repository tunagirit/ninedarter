//! The pieces every screen is made of, in the Material 3 Expressive style. (js/ui.js)
use crate::flags::{flag_url, is_country};
use crate::js;
use crate::view::*;
use futures_channel::oneshot;
use nd_core::{json::J, numbers::fixed, state};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement, PointerEvent};
use yew::prelude::*;

pub fn spawn(f: impl std::future::Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(f);
}
pub fn icon(n: &str) -> Html {
    ico(n, 0, false)
}
pub fn icon_s(n: &str, size: u32) -> Html {
    ico(n, size, false)
}
pub fn icon_f(n: &str) -> Html {
    ico(n, 0, true)
}
pub fn ico(n: &str, size: u32, fill: bool) -> Html {
    let style = (size > 0).then(|| format!("font-size:{size}px"));
    html! { <span class={if fill { "msr fill" } else { "msr" }} {style} aria-hidden="true">{n}</span> }
}

// ---------- shapes (polar curves) ----------
/// The outline of a shape in a 100 x 100 box
pub fn shape_path(name: &str) -> AttrValue {
    thread_local!(static DONE: RefCell<HashMap<String, AttrValue>> = RefCell::default());
    if name == "circle" {
        return AttrValue::Static("M50 0A50 50 0 1 1 50 100A50 50 0 1 1 50 0Z"); // in games, players who are not throwing
    }
    if let Some(d) = DONE.with_borrow(|m| m.get(name).cloned()) {
        return d;
    }
    let (k, a) = match name {
        "flower" => (8.0, 0.13),
        "clover" => (4.0, 0.2),
        "sunny" => (8.0, 0.09),
        "burst" => (12.0, 0.065),
        "pill" => (2.0, 0.12),
        "gem" => (5.0, 0.1),
        "puffy" => (6.0, 0.09),
        _ => (9.0, 0.075), // cookie
    };
    let r0 = 50.0 / (1.0 + a);
    let mut d = String::new();
    for i in 0..=144 {
        let t = f64::from(i) / 144.0 * std::f64::consts::TAU;
        let r = r0 * (1.0 + a * (k * t).cos());
        d += &format!("{}{} {}", if i > 0 { 'L' } else { 'M' }, fixed(50.0 + r * t.sin(), 2), fixed(50.0 - r * t.cos(), 2));
    }
    let d = AttrValue::from(d + "Z");
    DONE.with_borrow_mut(|m| m.insert(name.into(), d.clone()));
    d
}
pub fn shape(name: &str, class: &'static str, style: &'static str) -> Html {
    html! { <svg {class} {style} viewBox="0 0 100 100" aria-hidden="true"><path d={shape_path(name)} fill="currentColor" /></svg> }
}

/// size: "", "l", "xl", "xxl"
pub fn avatar(p: &J, size: &str) -> Html {
    avatar_x(p, size, false, false)
}
/// round: a plain circle instead of the player's shape (in games: not their turn)
pub fn avatar_x(p: &J, size: &str, spin: bool, round: bool) -> Html {
    if p.no() {
        return Html::default();
    }
    let bot = p["bot"].yes();
    let gs = state::get();
    let me = !bot && (p["kind"].s() == "me" || (p["id"].yes() && p["id"] == gs["profile"]["localId"]));
    let mine = |k: &str, own: &str| if me { gs["account"][k].or_no(&gs["profile"][own]) } else { J::Null };
    let photo = p["photo"].or_no(mine("avatar", "photo"));
    let photo = nd_core::remote::safe_photo(&photo, crate::cloud::server()).map(String::from);
    let hue = p["hue"].num().or_else(|| p["hue"].s().parse().ok()).filter(|h| h.is_finite()).map_or(285.0, |h| h.round().rem_euclid(360.0));
    // small nationality flag at the bottom right
    let country = p["country"].or_no(if me { mine("country", "country") } else { gs["friends"].a().iter().find(|f| f["id"] == p["id"]).map_or(J::Null, |f| f["country"].clone()) });
    let flag = (!bot && is_country(country.s())).then(|| html! { <img class="av-flag" src={flag_url(country.s())} alt={country.text()} crossorigin="anonymous" loading="lazy" draggable="false" /> }).unwrap_or_default();
    let name = if round { "circle" } else { known_shape(p["shape"].s()) };
    let d = shape_path(name);
    let class = format!("avatar {}{size}{}", if photo.is_some() { "photo " } else { "" }, if spin { " spin" } else { "" });
    let style = crate::js::hue("--ph", hue);
    if let Some(photo) = photo {
        let id = format!("av-{name}");
        return html! {
            <div {class} {style}>
                <svg viewBox="0 0 100 100" aria-hidden="true"><defs><clipPath id={id.clone()}><path d={d.clone()} /></clipPath></defs>
                    <path {d} /><image href={photo} x="0" y="0" width="100" height="100" preserveAspectRatio="xMidYMid slice" clip-path={format!("url(#{id})")} /></svg>
                {flag}
            </div>
        };
    }
    let letter = p["name"].or_no("?").s().trim().chars().next().map(|c| c.to_uppercase().to_string());
    html! {
        <div {class} {style}>
            <svg viewBox="0 0 100 100" aria-hidden="true"><path {d} /></svg>
            if bot { {ico("smart_toy", match size { "xl" => 40, "l" => 28, _ => 20 }, true)} } else { <span>{letter}</span> }
            {flag}
        </div>
    }
}
/// One of the fixed words; anything else is a cookie.
fn known_shape(name: &str) -> &'static str {
    SHAPES.iter().find(|s| **s == name).copied().unwrap_or("cookie")
}
pub const SHAPES: [&str; 9] = ["cookie", "flower", "clover", "sunny", "burst", "pill", "gem", "puffy", "circle"];
// ---------- buttons ----------
/// class: kind and size, e.g. "filled m". ic: "" for none
pub fn btn(class: &str, ic: &str, label: impl Into<Html>, on: impl Fn() + 'static) -> Html {
    btn_if(true, class, ic, label, on)
}
pub fn btn_if(enabled: bool, class: &str, ic: &str, label: impl Into<Html>, on: impl Fn() + 'static) -> Html {
    let label: Html = label.into();
    html! { <button type="button" class={format!("btn {class}")} onclick={move |_: MouseEvent| on()} disabled={!enabled}>if !ic.is_empty() { {icon(ic)} }{label}</button> }
}
pub fn icon_btn(class: &str, ic: &str, title: impl Into<AttrValue>, on: impl Fn() + 'static) -> Html {
    icon_btn_if(true, class, ic, title, on)
}
pub fn icon_btn_if(enabled: bool, class: &str, ic: &str, title: impl Into<AttrValue>, on: impl Fn() + 'static) -> Html {
    let title = title.into();
    html! { <button class={format!("btn icon-btn {class}")} onclick={move |_: MouseEvent| on()} title={title.clone()} aria-label={title} disabled={!enabled}>{icon(ic)}</button> }
}

/// One choice of a button group. icon: None = a check mark when chosen, Some("") = never one
pub struct Opt<T> {
    pub value: T,
    pub label: Html,
    pub icon: Option<&'static str>,
}
pub fn opt<T>(value: T, label: impl Into<Html>) -> Opt<T> {
    Opt { value, label: label.into(), icon: None }
}
pub fn opt_plain<T>(value: T, label: impl Into<Html>) -> Opt<T> {
    Opt { value, label: label.into(), icon: Some("") }
}
pub fn opt_icon<T>(value: T, label: impl Into<Html>, icon: &'static str) -> Opt<T> {
    Opt { value, label: label.into(), icon: Some(icon) }
}
/// Connected button group (single select). class: "s", "wrap"
pub fn seg<T: PartialEq + Clone + 'static>(class: &str, value: &T, options: Vec<Opt<T>>, on: impl Fn(T) + 'static) -> Html {
    let on = Rc::new(on);
    html! {
        <div class={format!("bgroup {class}")} role="radiogroup">
            { for options.into_iter().map(|o| {
                let (sel, on, v) = (o.value == *value, on.clone(), o.value);
                let ic = o.icon.unwrap_or("check");
                html! { <button class={if sel { "seg on" } else { "seg" }} role="radio" aria-checked={sel.to_string()} onclick={move |_: MouseEvent| { haptic(8); on(v.clone()) }}>
                    if sel && !ic.is_empty() { {icon_s(ic, 18)} }{o.label}</button> }
            }) }
        </div>
    }
}
pub fn switch(checked: bool, label: impl Into<AttrValue>, on: impl Fn(bool) + 'static) -> Html {
    let onchange = move |e: Event| {
        haptic(8);
        on(e.target_unchecked_into::<HtmlInputElement>().checked());
    };
    html! { <label class="switch"><input type="checkbox" {checked} aria-label={label.into()} {onchange} /><span class="track"></span><span class="thumb"></span></label> }
}
/// The text typed into a field
pub fn typed(f: impl Fn(String) + 'static) -> impl Fn(InputEvent) + 'static {
    move |e| f(e.target_unchecked_into::<HtmlInputElement>().value())
}
pub fn on_enter(f: impl Fn() + 'static) -> impl Fn(KeyboardEvent) + 'static {
    move |e| {
        if e.key() == "Enter" {
            f()
        }
    }
}

struct Drag {
    id: i32,
    x: f64,
    y: f64,
    active: bool,
    last: f64,
}
#[derive(Properties)]
pub struct SliderProps {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    pub label: AttrValue,
    pub on: Rc<dyn Fn(f64)>,
}
impl PartialEq for SliderProps {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}
/// Touch-friendly slider. The whole track is the touch target (tap to jump, drag horizontally anywhere), vertical swipes
/// still scroll the page, and changes are slowed down while dragging so heavy handlers (e.g. saving settings) don't make
/// the drag stutter. Keyboard and screen readers keep the native range input.
#[component]
pub fn Slider(p: &SliderProps) -> Html {
    let local = use_state(|| None::<f64>);
    let drag = use_mut_ref(|| None::<Drag>);
    let wait = use_mut_ref(|| 0);
    let el = use_node_ref();
    let shown = local.unwrap_or(p.value);
    let pct = (shown - p.min) / (p.max - p.min) * 100.0;
    let (min, max, step, on) = (p.min, p.max, p.step, p.on.clone());
    let value_at = with!(el; Rc::new(move |x: f64| {
        let Some(r) = el.cast::<HtmlElement>().map(|e| e.get_bounding_client_rect()) else { return min };
        let f = ((x - r.left()) / r.width()).clamp(0.0, 1.0);
        let v = ((min + f * (max - min)) / step + 0.5).floor() * step;
        ((v * 1e6).round() / 1e6).clamp(min, max)
    }));
    let emit = with!(local, drag, wait, on; Rc::new(move |v: f64| {
        local.set(Some(v));
        let now = js::clock();
        stop_later(wait.replace(0));
        if let Some(d) = &mut *drag.borrow_mut() {
            if now - d.last <= 60.0 {
                wait.replace(later(70, with!(drag, on; move || {
                    if let Some(d) = &mut *drag.borrow_mut() { d.last = js::clock(); }
                    on(v);
                })));
                return;
            }
            d.last = now;
        }
        on(v);
    }));
    let capture = with!(el; move |id: i32| { let _ = el.cast::<HtmlElement>().map(|e| e.set_pointer_capture(id)); });
    let down = with!(drag, value_at, emit, capture; move |e: PointerEvent| {
        let mouse = e.pointer_type() == "mouse";
        if mouse && e.button() != 0 { return; }
        let (x, y) = js::pointer(&e);
        drag.replace(Some(Drag { id: e.pointer_id(), x, y, active: mouse, last: 0.0 }));
        if mouse { capture(e.pointer_id()); emit(value_at(x)); }
        e.prevent_default();
    });
    let moved = with!(drag, value_at, emit; move |e: PointerEvent| {
        let (x, y) = js::pointer(&e);
        {
            let mut q = drag.borrow_mut();
            let Some(d) = q.as_mut().filter(|d| d.id == e.pointer_id()) else { return };
            if !d.active {
                let (dx, dy) = ((x - d.x).abs(), (y - d.y).abs());
                if dy > 8.0 && dy > dx { *q = None; return; } // vertical swipe: let the page scroll
                if dx < 4.0 { return; }
                d.active = true;
                capture(e.pointer_id());
            }
        }
        emit(value_at(x));
    });
    let stop = with!(drag, wait, local; Rc::new(move || { stop_later(wait.replace(0)); local.set(None); drag.replace(None) }));
    let up = with!(drag, stop, on; Rc::new(move |e: PointerEvent, only_drag: bool| {
        if !drag.borrow().as_ref().is_some_and(|d| d.id == e.pointer_id() && (d.active || !only_drag)) { return; }
        // a tap (no drag) jumps to the tapped position
        if let Some(d) = stop() { on(value_at(if d.active { js::pointer(&e).0 } else { d.x })); }
    }));
    let input = with!(drag, on; move |e: InputEvent| if drag.borrow().is_none() { on(e.target_unchecked_into::<HtmlInputElement>().value_as_number()) });
    html! {
        <input ref={el} class="slider" type="range" min={min.to_string()} max={max.to_string()} step={step.to_string()} value={shown.to_string()} aria-label={p.label.clone()} style={format!("--pct:{pct}%")}
            oninput={input} onpointerdown={down} onpointermove={moved} onpointerup={with!(up; move |e| up(e, false))} onpointercancel={move |_: PointerEvent| { stop(); }} onlostpointercapture={move |e| up(e, true)} />
    }
}
pub fn slider(min: f64, max: f64, step: f64, value: f64, label: impl Into<AttrValue>, on: impl Fn(f64) + 'static) -> Html {
    html! { <Slider {min} {max} {step} {value} label={label.into()} on={Rc::new(on) as Rc<dyn Fn(f64)>} /> }
}

/// The wavy progress bar. id: one word, different for each bar on the page
pub fn wavy(id: &str, value: f64, max: f64) -> Html {
    let w = 300.0;
    let x = f64::max(6.0, w * if max != 0.0 { (value / max).clamp(0.0, 1.0) } else { 0.0 });
    let mut d = String::from("M2 8");
    let mut i = 2.0;
    while i <= x + 24.0 {
        d += &format!(" L{i} {}", fixed(8.0 + (i / 24.0 * std::f64::consts::TAU).sin() * 3.0, 2));
        i += 2.0;
    }
    html! {
        <svg class="wavy" viewBox={format!("0 0 {w} 16")} preserveAspectRatio="none" role="progressbar" aria-valuenow={value.to_string()} aria-valuemax={max.to_string()}>
            <defs><clipPath id={id.to_string()}><rect x="0" y="0" width={x.to_string()} height="16" /></clipPath></defs>
            <line class="track" x1={f64::min(w - 2.0, x + 8.0).to_string()} y1="8" x2={(w - 2.0).to_string()} y2="8" />
            <g clip-path={format!("url(#{id})")}><path class="ind wave" {d} /></g>
        </svg>
    }
}
pub fn empty_state(ic: &str, title: &str, text: &str, more: Html) -> Html {
    html! {
        <div class="empty">
            <div style="position:relative;width:120px;height:120px;display:grid;place-items:center">
                {shape("cookie", "", "position:absolute;inset:0;width:100%;height:100%;color:var(--secondary-container)")}{icon_s(ic, 48)}
            </div>
            <div class="title-l" style="color:var(--on-surface)">{title}</div>
            if !text.is_empty() { <div class="body-m">{text}</div> }
            {more}
        </div>
    }
}

// ---------- haptics ----------
/// on, off, on ... in milliseconds
pub fn haptics(ms: [i32; 3]) {
    if state::setting("vibrate").yes() {
        let _ = js::call(&js::navigator_object(), "vibrate", &[js::from_j(&J::from(ms))]);
    }
}
pub fn haptic(ms: u32) {
    if state::setting("vibrate").yes() {
        let _ = js::call(&js::navigator_object(), "vibrate", &[ms.into()]);
    }
}

// ---------- dialogs and snackbar ----------
struct Open {
    id: u32,
    body: Html,
    dismiss: Rc<dyn Fn()>,
}
thread_local! {
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(vec![]) };
    static OPEN_TOPIC: Topic = Topic::default();
    static IDS: Cell<u32> = const { Cell::new(0) };
    static SNACK: RefCell<Option<Snack>> = const { RefCell::new(None) };
    static SNACK_TOPIC: Topic = Topic::default();
}
fn next_id() -> u32 {
    IDS.with(|n| {
        n.set(n.get() + 1);
        n.get()
    })
}
/// Closes a dialog with an answer
pub struct Close<T: 'static> {
    id: u32,
    tx: &'static RefCell<Option<oneshot::Sender<Option<T>>>>,
}
impl<T> Clone for Close<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Close<T> {}
impl<T> Close<T> {
    pub fn with(&self, v: T) {
        self.end(Some(v));
    }
    pub fn cancel(&self) {
        self.end(None);
    }
    fn end(&self, v: Option<T>) {
        OPEN.with_borrow_mut(|l| l.retain(|d| d.id != self.id));
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(v);
        }
        tell(&OPEN_TOPIC);
    }
}
/// Show a dialog; its `make` works as in `view`. The answer is None when it was closed without one.
pub fn open_dialog<T: 'static, D: Fn() -> Html + 'static>(make: impl FnOnce(Cx, Close<T>) -> D + 'static) -> impl std::future::Future<Output = Option<T>> {
    let (tx, rx) = oneshot::channel();
    let close = Close { id: next_id(), tx: Box::leak(Box::new(RefCell::new(Some(tx)))) };
    let body = view(0, move |c| make(c, close));
    OPEN.with_borrow_mut(|l| l.push(Open { id: close.id, body, dismiss: Rc::new(move || close.cancel()) }));
    tell(&OPEN_TOPIC);
    async move { rx.await.ok().flatten() }
}
fn dismiss(id: Option<u32>) {
    let f = OPEN.with_borrow(|l| l.iter().rfind(|d| id.is_none_or(|id| id == d.id)).map(|d| d.dismiss.clone()));
    if let Some(f) = f {
        f()
    }
}
pub fn dialog_host() -> Html {
    view("dialogs", |c| {
        c.on(&OPEN_TOPIC);
        c.listen(&js::window(), "keydown", |e| {
            if e.unchecked_ref::<web_sys::KeyboardEvent>().key() == "Escape" {
                dismiss(None);
            }
        });
        || OPEN.with_borrow(|l| l.iter().map(|d| {
            let id = d.id;
            let onclick = move |e: MouseEvent| {
                if e.target().is_some_and(|t| t.unchecked_into::<web_sys::Element>().class_list().contains("scrim")) {
                    dismiss(Some(id));
                }
            };
            html! { <div key={id} class="scrim" {onclick}><div class="dialog" role="dialog" aria-modal="true">{d.body.clone()}</div></div> }
        }).collect::<Html>())
    })
}
#[derive(Default, Clone)]
pub struct Ask {
    pub title: String,
    pub text: String,
    pub ok: &'static str,
    pub cancel: &'static str,
    pub icon: &'static str,
    pub danger: bool,
}
/// Yes or no?
pub async fn confirm(q: Ask) -> bool {
    let make = move |_: Cx, close: Close<bool>| {
        move || html! { <>
            if !q.icon.is_empty() { <div class="icon-head">{icon_s(q.icon, 28)}</div> }
            <div class="headline-s" style={(!q.icon.is_empty()).then_some("text-align:center")}>{&q.title}</div>
            if !q.text.is_empty() { <div class="body-m muted">{&q.text}</div> }
            <div class="actions">
                {btn("text", "", q.cancel, move || close.with(false))}
                {btn(if q.danger { "danger" } else { "filled" }, "", q.ok, move || close.with(true))}
            </div>
        </> }
    };
    open_dialog(make).await == Some(true)
}

struct Snack {
    id: u32,
    text: String,
    action: Option<(&'static str, Rc<dyn Fn()>)>,
}
pub fn snack(text: impl Into<String>) {
    show_snack(text.into(), None);
}
fn show_snack(text: String, action: Option<(&'static str, Rc<dyn Fn()>)>) {
    let (id, ms) = (next_id(), if action.is_some() { 5000 } else { 2600 });
    SNACK.replace(Some(Snack { id, text, action }));
    tell(&SNACK_TOPIC);
    later(ms, move || {
        if SNACK.with_borrow(|s| s.as_ref().is_some_and(|s| s.id == id)) {
            hide_snack();
        }
    });
}
fn hide_snack() {
    SNACK.replace(None);
    tell(&SNACK_TOPIC);
}
pub fn snack_host() -> Html {
    view("snack", |c| {
        c.on(&SNACK_TOPIC);
        || SNACK.with_borrow(|s| s.as_ref().map_or_else(Html::default, |s| {
            let action = s.action.clone().map(|(label, f)| html! { <button class="btn text xs" style="color:var(--inverse-primary)" onclick={move |_: MouseEvent| { f(); hide_snack() }}>{label}</button> });
            html! { <div class="snackbar" key={s.id} role="status">{&s.text}{action}</div> }
        }))
    })
}

pub fn confetti() {
    let bx: HtmlElement = js::element("div");
    bx.set_class_name("confetti");
    let h = state::setting("hue").n();
    let r = nd_core::env::random;
    for i in 0..70 {
        let c: HtmlElement = js::element("i");
        let hue = [h, h + 70.0, h + 180.0, 90.0][i % 4];
        c.style().set_css_text(&format!(
            "left:{}%;background:{};animation-delay:{}s;animation-duration:{}s;border-radius:{}",
            r() * 100.0, crate::js::color(0.75, 0.17, hue), r() * 0.6, 1.8 + r() * 1.4, if i % 3 > 0 { "3px" } else { "50%" }
        ));
        let _ = bx.append_child(&c);
    }
    if let Some(b) = js::document().body() {
        let _ = b.append_child(&bx);
    }
    later(4000, move || bx.remove());
}

// ---------- shared by several screens (js/screens/common.js) ----------
/// back: a link, "history", or "" for no button
pub fn top_bar(title: impl Into<Html>, back: &'static str, more: Html) -> Html {
    let onclick = move |e: MouseEvent| {
        if back == "history" {
            e.prevent_default();
            let _ = js::window().history().and_then(|h| h.back());
        }
    };
    html! {
        <header class="topbar">
            if !back.is_empty() { <a class="btn icon-btn" href={back} title={nd_core::i18n::t("common.back")} {onclick}>{icon("arrow_back")}</a> }
            <div class="title headline-s">{title.into()}</div>{more}
        </header>
    }
}
pub fn stepper(value: i64, max: i64, label: &'static str, on: impl Fn(i64) + 'static) -> Html {
    stepper_by(1, value, max, label, on)
}
pub fn stepper_by(by: i64, value: i64, max: i64, label: &'static str, on: impl Fn(i64) + 'static) -> Html {
    let on = Rc::new(on);
    html! {
        <div class="row" style="gap:8px" role="group" aria-label={label}>
            {icon_btn_if(value > 1, "tonal", "remove", "-", with!(on; move || on((value - by).max(1))))}
            <div class="headline-m num" style="min-width:48px;text-align:center">{value}</div>
            {icon_btn_if(value < max, "tonal", "add", "+", move || on((value + by).min(max)))}
        </div>
    }
}
/// Focus an element once it is there
pub fn focus_soon(r: &NodeRef) {
    let r = r.clone();
    later(30, move || {
        if let Some(e) = r.cast::<HtmlElement>() {
            let _ = e.focus();
        }
    });
}
