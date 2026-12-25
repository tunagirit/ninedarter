//! "Who starts?" before a match: closest to the bull, coin toss, or the order as listed.
//! Each side is represented by its top player (long-press a player on the bull board to pick another member).
use crate::js;
use crate::ui::*;
use crate::view::*;
use nd_core::darts::{gauss, r, BOARD_ORDER};
use nd_core::i18n::{t, tv};
use nd_core::{bot, env, json::J, numbers::fixed};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use yew::prelude::*;

#[derive(Clone)]
pub struct Side {
    pub name: String,
    /// top player first
    pub members: Vec<J>,
}
/// The side that starts and, per side, the member who threw at the bull (that member moves to the top of the team)
pub struct Starter {
    pub first: usize,
    pub reps: Vec<usize>,
}
/// None when cancelled
pub async fn choose_starter(sides: Vec<Side>) -> Option<Starter> {
    thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) }); // a double tap must not open the menu twice
    if BUSY.replace(true) {
        return None;
    }
    let r = choose(sides).await;
    BUSY.set(false);
    r
}
async fn choose(sides: Vec<Side>) -> Option<Starter> {
    let (two, top) = (sides.len() == 2, sides[0].name.clone());
    let how = open_dialog(move |_, close: Close<&'static str>| {
        let opt = move |id: &'static str, class: &'static str, ic: &'static str, size, title: &'static str, sub: String| {
            html! { <button {class} onclick={move |_: MouseEvent| close.with(id)}><span class="ico">{icon_s(ic, size)}</span><span><b>{t(title)}</b><small>{sub}</small></span></button> }
        };
        move || html! { <>
            <div class="icon-head">{icon_s("flag", 32)}</div>
            <div class="headline-s" style="text-align:center">{t("start.title")}</div>
            <div class="body-m muted" style="text-align:center">{t("start.sub")}</div>
            <div class="start-opts">
                {opt("bull", "start-opt", "adjust", 30, "start.bull", t("start.bullSub").into())}
                if two { {opt("coin", "start-opt", "toll", 30, "start.coin", t("start.coinSub").into())} }
                {opt("order", "start-opt quiet", "format_list_numbered", 26, "start.order", tv("start.orderSub", &[("name", &top)]))}
            </div>
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}</div>
        </> }
    })
    .await?;
    let reps = vec![0; sides.len()];
    match how {
        "order" => Some(Starter { first: 0, reps }),
        "coin" => coin_toss(sides).await.map(|first| Starter { first, reps }),
        _ => bull_off(sides).await,
    }
}

async fn coin_toss(sides: Vec<Side>) -> Option<usize> {
    open_dialog(move |c, close: Close<usize>| {
        let res = c.sig(None::<usize>);
        let spin = c.sig(0); // total rotation in degrees
        let busy = c.sig(false);
        let wait = c.timer();
        let toss = move || {
            if busy.get() {
                return;
            }
            let w = usize::from(env::random() >= 0.5);
            haptic(20);
            busy.set(true);
            res.set(None);
            // land on face w (0 = front, 1 = back) after several turns
            spin.set((spin.get() as u32).div_ceil(360) * 360 + 360 * 6 + if w == 1 { 180 } else { 0 });
            wait.set(2300, move || {
                res.set(Some(w));
                busy.set(false);
                haptic(40);
            });
        };
        wait.set(350, toss);
        move || {
            let face = |i: usize| html! { <div class={if i == 1 { "coin-face back" } else { "coin-face" }}>{avatar(&sides[i].members[0], "xl")}<span class="coin-name">{&sides[i].name}</span></div> };
            let (b, r) = (busy.get(), res.get());
            let say = match r {
                Some(w) => tv("start.starts", &[("name", &sides[w].name)]),
                None => if b { t("start.tossing") } else { "" }.into(),
            };
            html! { <>
                <div class="headline-s" style="text-align:center">{t("start.coin")}</div>
                <div class="coin-stage"><div class={if b { "coin flying" } else { "coin" }} style={format!("transform: rotateY({}deg)", spin.get())}>{face(0)}{face(1)}</div><div class={if b { "coin-shadow flying" } else { "coin-shadow" }}></div></div>
                <div class="coin-result title-l" aria-live="polite">{say}</div>
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}
                    {btn_if(!b, "tonal", "replay", t("start.again"), toss)}
                    {btn_if(r.is_some(), "filled", "play_arrow", t("setup.start"), move || if let Some(r) = r { close.with(r) })}</div>
            </> }
        }
    })
    .await
}

// ---------- the bull-off on a board ----------
const VIEW: f64 = 238.0; // the whole board: playing area (170 mm) + number ring
const SEG: [&str; 2] = ["#1d1d1f", "#efe6cf"]; // singles: black / cream
const RING: [&str; 2] = ["#d1262f", "#1d8a4c"]; // doubles and trebles: red / green

fn arc(r1: f64, r2: f64, a1: f64, a2: f64) -> String {
    let p = |r: f64, a: f64| format!("{} {}", a.sin() * r, -a.cos() * r);
    format!("M{} A{r2} {r2} 0 0 1 {} L{} A{r1} {r1} 0 0 0 {} Z", p(r2, a1), p(r2, a2), p(r1, a2), p(r1, a1))
}
/// The parts of the board that never change
fn board_face() -> Html {
    let part = |r1, r2, a1, a2, fill: &'static str| html! { <path d={arc(r1, r2, a1, a2)} {fill} /> };
    let at = |i: usize, d: f64| (i as f64 * 18.0 + d).to_radians();
    let segs = (0..20).map(|i| {
        let (a1, a2, k) = (at(i, -9.0), at(i, 9.0), i % 2);
        html! { <>{part(r::OUTER_BULL, r::TREBLE_IN, a1, a2, SEG[k])}{part(r::TREBLE_IN, r::TREBLE_OUT, a1, a2, RING[k])}{part(r::TREBLE_OUT, r::DOUBLE_IN, a1, a2, SEG[k])}{part(r::DOUBLE_IN, r::DOUBLE_OUT, a1, a2, RING[k])}</> }
    });
    let wire = |i| {
        let (s, c) = at(i, -9.0).sin_cos();
        html! { <line x1={(s * r::OUTER_BULL).to_string()} y1={(-c * r::OUTER_BULL).to_string()} x2={(s * r::DOUBLE_OUT).to_string()} y2={(-c * r::DOUBLE_OUT).to_string()} /> }
    };
    let num = |(i, n): (usize, &i32)| {
        let (s, c) = at(i, 0.0).sin_cos();
        html! { <text x={(s * 191.0).to_string()} y={(-c * 191.0).to_string()} class="bb-num">{*n}</text> }
    };
    html! { <>
        <defs>
            <path id="bb-top" d="M -219 0 A 219 219 0 0 1 219 0" />
            <path id="bb-bottom" d="M -226 0 A 226 226 0 0 0 226 0" />
        </defs>
        <circle r={(VIEW - 2.0).to_string()} fill="#141416" stroke="#2c2c30" stroke-width="4" />
        <circle r={(r::DOUBLE_OUT + 2.0).to_string()} fill="#0d0d0e" />
        { for segs }
        <circle r={r::OUTER_BULL.to_string()} fill={RING[1]} /><circle r={r::BULL.to_string()} fill={RING[0]} />
        <g stroke="#c9c2ad" stroke-width="0.8" fill="none" opacity="0.85">{ for (0..20).map(wire) }
            { for [r::BULL, r::OUTER_BULL, r::TREBLE_IN, r::TREBLE_OUT, r::DOUBLE_IN, r::DOUBLE_OUT].iter().map(|r| html! { <circle r={r.to_string()} /> }) }</g>
        { for BOARD_ORDER.iter().enumerate().map(num) }
        <text class="bb-brand"><textPath href="#bb-top" startOffset="50%" text-anchor="middle">{"ninedarter"}</textPath></text>
        <text class="bb-brand small"><textPath href="#bb-bottom" startOffset="50%" text-anchor="middle">{"ninedarter · every dart counts"}</textPath></text>
    </> }
}
#[derive(Clone, PartialEq)]
struct Mark {
    x: f64,
    y: f64,
    hue: f64,
    label: String,
}
#[derive(Clone, Copy)]
struct Hold {
    x: f64,
    y: f64,
    zoomed: bool,
}
/// A tap marks right away; press and hold zooms into that spot, slide to fine-tune, release to mark.
fn board(marks: impl Fn() -> Vec<Mark> + 'static, on: Rc<dyn Fn(f64, f64)>) -> Html {
    view("board", move |c| {
        let zoom = c.sig(None::<(f64, f64)>);
        let aim = c.sig(None::<(f64, f64)>);
        let hold = c.sig(None::<Hold>);
        let wait = c.timer();
        let face = board_face();
        c.on(&MARKS);
        let to_mm = |e: &PointerEvent| -> Option<(f64, f64)> {
            let svg: web_sys::SvgsvgElement = e.target()?.dyn_into::<web_sys::Element>().ok()?.closest("svg").ok()??.unchecked_into();
            let p = svg.create_svg_point();
            let (x, y) = js::pointer(&e);
            p.set_x(x as f32);
            p.set_y(y as f32);
            let p = p.matrix_transform(&svg.get_screen_ctm()?.inverse().ok()?);
            Some((f64::from(p.x()), f64::from(p.y())))
        };
        let reset = move || {
            wait.stop();
            hold.put(None);
            zoom.put(None);
            aim.set(None);
        };
        let down = move |e: PointerEvent| {
            let Some((x, y)) = to_mm(&e) else { return };
            if let Some(svg) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|t| t.closest("svg").ok().flatten()) {
                let _ = svg.set_pointer_capture(e.pointer_id());
            }
            hold.put(Some(Hold { x, y, zoomed: false }));
            wait.set(320, move || {
                hold.put(Some(Hold { x, y, zoomed: true }));
                zoom.put(Some((x, y)));
                aim.set(Some((x, y)));
                haptic(12);
            });
        };
        let moved = move |e: PointerEvent| if hold.get().is_some_and(|h| h.zoomed) { aim.set(to_mm(&e)) };
        let up = move |e: PointerEvent| {
            let Some(h) = hold.get() else { return };
            let p = if h.zoomed { to_mm(&e) } else { Some((h.x, h.y)) };
            reset();
            if let Some((x, y)) = p {
                on(x, y);
            }
        };
        let up = Rc::new(up);
        move || {
            const Z: f64 = 40.0; // half of the zoomed view in mm (about 6x)
            let z = zoom.get();
            let view_box = z.map_or(format!("{} {} {} {}", -VIEW, -VIEW, VIEW * 2.0, VIEW * 2.0), |(x, y)| format!("{} {} {} {}", x - Z, y - Z, Z * 2.0, Z * 2.0));
            let up = up.clone();
            let dart = |m: Mark| html! {
                <g class="bull-dart" transform={format!("translate({} {}) scale({})", m.x, m.y, if z.is_some() { 0.3 } else { 1.0 })} style={crate::js::hue("--ph", m.hue)}>
                    <circle r="10" class="halo" /><circle r="4.5" class="tip" /><text y="-14" text-anchor="middle">{m.label}</text></g>
            };
            html! {
                <svg class={if z.is_some() { "bull-board zoomed" } else { "bull-board" }} viewBox={view_box} onpointerdown={down} onpointermove={moved} onpointerup={move |e| up(e)} onpointercancel={move |_: PointerEvent| reset()} role="img" aria-label={t("start.boardLabel")}>
                    {face.clone()}
                    { for marks().into_iter().map(dart) }
                    if let Some((x, y)) = aim.get() { <g class="bb-aim" transform={format!("translate({x} {y})")}><circle r="2.2" /><line x1="-7" x2="-3" /><line x1="3" x2="7" /><line y1="-7" y2="-3" /><line y1="3" y2="7" /></g> }
                </svg>
            }
        }
    })
}
thread_local!(static MARKS: Topic = Topic::default());

type Point = Option<(f64, f64)>;
#[derive(Clone)]
struct Bull {
    /// which member stands for each side
    reps: Vec<usize>,
    /// mm, y down
    marks: Vec<Point>,
    active: usize,
    /// side whose thrower is being changed
    picking: Option<usize>,
    /// side whose dart is being moved (chosen by tapping its chip)
    editing: Option<usize>,
}
impl Bull {
    fn dist(&self, i: usize) -> Option<f64> {
        self.marks[i].map(|(x, y)| x.hypot(y))
    }
    fn done(&self) -> bool {
        self.marks.iter().all(Option::is_some)
    }
    fn best(&self) -> Vec<usize> {
        if !self.done() {
            return vec![];
        }
        let d: Vec<f64> = (0..self.marks.len()).filter_map(|i| self.dist(i)).collect();
        let best = d.iter().copied().fold(f64::INFINITY, f64::min);
        (0..d.len()).filter(|&i| (d[i] - best).abs() < 0.05).collect()
    }
    fn winner(&self) -> Option<usize> {
        match self.best()[..] {
            [w] => Some(w),
            _ => None,
        }
    }
}
async fn bull_off(sides: Vec<Side>) -> Option<Starter> {
    let n = sides.len();
    let sides = Rc::new(sides);
    open_dialog(move |c, close: Close<Starter>| {
        let b = c.sig(Bull { reps: vec![0; n], marks: vec![None; n], active: 0, picking: None, editing: None });
        let press = c.sig(false); // a finger is down on a chip
        let (hold, bot_wait) = (c.timer(), c.timer());
        let player = { let sides = sides.clone(); move |b: &Bull, i: usize| sides[i].members[b.reps[i]].clone() };
        let mark = move |x: f64, y: f64| {
            let mut s = b.get();
            // a dart that is already on the board only moves after its player was tapped (edit)
            if s.picking.is_some() || (s.marks[s.active].is_some() && s.editing != Some(s.active)) {
                return;
            }
            haptic(15);
            s.marks[s.active] = Some((x, y));
            s.editing = None;
            s.active = (1..=n).map(|k| (s.active + k) % n).find(|&j| s.marks[j].is_none()).unwrap_or(s.active);
            b.set(s);
        };
        // bots throw their own dart at the bull
        let p = player.clone();
        c.watch(move || b.with(|b| (b.active, b.marks.clone(), b.reps.clone())), move |(active, marks, _)| {
            bot_wait.stop();
            tell(&MARKS);
            let bot = b.with(|b| p(b, *active))["bot"].i();
            if bot > 0 && marks[*active].is_none() {
                bot_wait.set(700, move || {
                    let s = bot::level(bot).dsig * 1.6;
                    mark(gauss() * s, gauss() * s);
                });
            }
        });
        c.watch(move || b.with(Bull::winner), |w| if w.is_some() {
            haptic(40);
            confetti();
        });
        let p = player.clone();
        let marks = move || b.with(|b| (0..n).filter_map(|i| {
            let (x, y) = b.marks[i]?;
            let p = p(b, i);
            Some(Mark { x, y, hue: p["hue"].or(285).n(), label: p["name"].s().chars().take(1).flat_map(char::to_uppercase).collect() })
        }).collect());
        let face = board(marks, Rc::new(mark));
        let sides = sides.clone();
        move || {
            let s = b.get();
            let (done, winner) = (s.done(), s.winner());
            let chip = |i: usize| {
                let (p, d, many) = (player(&s, i), s.dist(i), sides[i].members.len() > 1);
                // long press: choose another member of that side
                let down = move |_: PointerEvent| {
                    press.put(true);
                    hold.set(450, move || {
                        press.put(false);
                        if many {
                            haptic(25);
                            b.upd(|b| b.picking = Some(i));
                        }
                    });
                };
                let up = move |_: PointerEvent| {
                    hold.stop();
                    if !press.with(|p| *p) { return; }
                    press.put(false);
                    b.upd(|b| {
                        b.picking = None;
                        b.active = i;
                        b.editing = (b.marks[i].is_some() && b.editing != Some(i)).then_some(i);
                    });
                    haptic(8);
                };
                let on = (i == s.active && !done) || s.editing == Some(i);
                let win = winner == Some(i) && s.editing.is_none();
                let far = match d {
                    None => if i == s.active { t("start.tapBoard") } else { "–" }.into(),
                    Some(d) if d <= r::BULL => t("game.redBull").into(),
                    Some(d) if d <= r::OUTER_BULL => t("start.singleBull").into(),
                    Some(d) => format!("{} mm", fixed(d, 1)),
                };
                html! {
                    <button class={format!("bull-chip{}{}", if on { " on" } else { "" }, if win { " win" } else { "" })} onpointerdown={down} onpointerup={up} onpointerleave={move |_: PointerEvent| hold.stop()} oncontextmenu={|e: MouseEvent| e.prevent_default()}>
                        {avatar(&p, "")}
                        <span class="bc-text"><span class="bc-name ellipsis">{p["name"].text()}</span>if sides[i].name != p["name"].s() { <span class="bc-side ellipsis">{&sides[i].name}</span> }</span>
                        <span class="bc-dist">{far}</span>
                        if d.is_some() { <span class="bc-edit">if s.editing == Some(i) { {t("start.tapToMove")} } else { {icon_s("edit", 13)}{" "}{t("start.edit")} }</span> }
                    </button>
                }
            };
            let pick = |side: usize| {
                let member = |(k, m): (usize, &J)| {
                    let onclick = move |_: MouseEvent| b.upd(|b| {
                        b.reps[side] = k;
                        b.active = side;
                        b.picking = None;
                    });
                    html! { <button class={if k == s.reps[side] { "chip on" } else { "chip" }} {onclick}>{avatar(m, "")}{m["name"].text()}</button> }
                };
                html! {
                    <div class="bull-pick">
                        <span class="label-l">{tv("start.pickThrower", &[("side", &sides[side].name)])}</span>
                        <div class="row wrap" style="gap:6px">{ for sides[side].members.iter().enumerate().map(member) }</div>
                    </div>
                }
            };
            let tie = done && winner.is_none();
            let again = move || b.upd(|b| {
                let best = b.best();
                b.editing = None;
                if tie {
                    b.active = best[0];
                    best.into_iter().for_each(|i| b.marks[i] = None);
                } else {
                    b.marks = vec![None; n];
                    b.active = 0;
                }
            });
            let say = match winner {
                _ if !done => tv("start.throwFor", &[("name", &player(&s, s.active)["name"].s())]),
                Some(w) => tv("start.starts", &[("name", &sides[w].name)]),
                None => t("start.tie").into(),
            };
            let reps = s.reps.clone();
            html! { <>
                <div class="headline-s">{t("start.bull")}</div>
                <div class="body-s muted" style="margin-top:-10px">{t(if sides.iter().any(|s| s.members.len() > 1) { "start.holdHint" } else { "start.zoomHint" })}</div>
                <div class={format!("bull-chips n{n}")}>{ for (0..n).map(chip) }</div>
                if let Some(i) = s.picking { {pick(i)} }
                {face.clone()}
                <div class="coin-result title-m" aria-live="polite">{say}</div>
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}
                    if s.marks.iter().any(Option::is_some) { {btn("tonal", "replay", t(if tie { "start.throwAgain" } else { "start.reset" }), again)} }
                    {btn_if(winner.is_some(), "filled", "play_arrow", t("setup.start"), move || if let Some(first) = winner { close.with(Starter { first, reps: reps.clone() }) })}</div>
            </> }
        }
    })
    .await
}
