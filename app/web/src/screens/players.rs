//! Offline player database (managed in the settings, chosen before a game)
use crate::ui::*;
use crate::view::*;
use nd_core::i18n::{t, tv};
use nd_core::{jo, json::J, numbers::{aggregate_x01, fmt1}, state};
use yew::prelude::*;

const HUES: [i64; 11] = [285, 320, 350, 20, 45, 80, 150, 175, 200, 235, 260];

/// The colour and shape buttons of a player
pub fn swatches(hues: &[i64], hue: f64, on: impl Fn(i64) + Copy + 'static) -> Html {
    html! {
        <div class="swatches">{ for hues.iter().map(|&h| html! {
            <button class={if h as f64 == hue { "swatch on" } else { "swatch" }} style={crate::js::hue("--sh", h as f64)} onclick={move |_: MouseEvent| on(h)} aria-label={format!("hue {h}")}></button>
        }) }</div>
    }
}
pub fn shape_buttons(shapes: &'static [&'static str], hue: f64, shape: &str, on: impl Fn(&'static str) + Copy + 'static) -> Html {
    html! {
        <div class="swatches">{ for shapes.iter().map(|&sh| html! {
            <button class={if sh == shape { "swatch on" } else { "swatch" }} style={format!("{};background:transparent;color:{}", crate::js::hue("--sh", hue), crate::js::color(0.6, 0.15, hue))} onclick={move |_: MouseEvent| on(sh)} aria-label={sh}>
                <svg viewBox="0 0 100 100" width="40" height="40"><path d={shape_path(sh)} fill="currentColor" /></svg></button>
        }) }</div>
    }
}
fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}
fn find(name: &str) -> Option<J> {
    state::get()["players"].a().iter().find(|x| same_name(x["name"].s(), name)).cloned()
}
#[derive(PartialEq)]
enum Edit {
    Saved,
    Delete,
}
async fn edit(p: J) {
    let q = p.clone();
    let r = open_dialog(move |c, close: Close<Edit>| {
        let name = c.sig(q["name"].text());
        let hue = c.sig(q["hue"].n());
        let shape = c.sig(q["shape"].or_no("cookie").text());
        let save = move || {
            let n = name.get().trim().to_string();
            if n.is_empty() {
                return;
            }
            if !same_name(&n, q["name"].s()) && find(&n).is_some() {
                return snack(tv("players.dup", &[("name", &n)]));
            }
            state::update(|s| {
                for x in s.at("players").list().iter_mut().filter(|x| x["id"] == q["id"]) {
                    x.set("name", &n).set("hue", hue.get()).set("shape", shape.get());
                }
            });
            close.with(Edit::Saved);
        };
        let save = std::rc::Rc::new(save);
        move || {
            let (h, s) = (hue.get(), shape.get());
            let (a, b) = (save.clone(), save.clone());
            html! { <>
                <div class="row" style="justify-content:center">{avatar(&jo! { "name": name.get(), "hue": h, "shape": &s }, "xl")}</div>
                <input class="textfield" value={name.get()} maxlength="24" oninput={typed(move |v| name.set(v))} placeholder={t("players.name")} onkeydown={on_enter(move || a())} />
                <div class="field"><span class="label-l">{t("players.color")}</span>{swatches(&HUES, h, move |h| hue.set(h as f64))}</div>
                <div class="field"><span class="label-l">{t("players.shape")}</span>{shape_buttons(&SHAPES, h, &s, move |s| shape.set(s.into()))}</div>
                <div class="actions">
                    {btn("text", "delete", t("common.delete"), move || close.with(Edit::Delete))}
                    <span class="grow"></span>
                    {btn("text", "", t("common.cancel"), move || close.cancel())}
                    {btn("filled", "", t("common.save"), move || b())}
                </div>
            </> }
        }
    })
    .await;
    if r != Some(Edit::Delete) {
        return;
    }
    let q = Ask { title: tv("players.deleteQ", &[("name", &p["name"].s())]), text: t("players.deleteText").into(), ok: t("common.delete"), cancel: t("common.cancel"), danger: true, icon: "person_remove" };
    if confirm(q).await {
        state::update(|s| s.at("players").list().retain(|x| x["id"] != p["id"]));
        snack(t("players.deleted"));
    }
}
/// Ask for a name and add an offline player. The answer is the new player, or the one who has that name already.
pub async fn new_player() -> Option<J> {
    open_dialog(|c, close: Close<J>| {
        let name = c.sig(String::new());
        let field = NodeRef::default();
        focus_soon(&field);
        let ok = move || {
            let n = name.get();
            if !n.trim().is_empty() {
                close.with(find(&n).unwrap_or_else(|| state::add_player(&n)));
            }
        };
        move || {
            let n = name.get();
            let (some, known) = (!n.trim().is_empty(), find(&n).is_some());
            html! { <>
                <div class="headline-s">{t("players.new")}</div>
                <div class="body-m muted">{t("players.newText")}</div>
                <input class="textfield" ref={field.clone()} placeholder={t("players.name")} value={n} maxlength="24" oninput={typed(move |v| name.set(v))} onkeydown={on_enter(ok)} />
                if some && known { <div class="body-s muted">{t("players.existsHint")}</div> }
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn_if(some, "filled", "", t(if known { "players.select" } else { "common.add" }), ok)}</div>
            </> }
        }
    })
    .await
}
pub fn offline_players() -> Html {
    view("offline-players", |c| {
        c.store();
        || {
            let st = state::get();
            let row = |p: &J| {
                let a = aggregate_x01(&st["matches"], p["id"].s());
                let q = p.clone();
                html! {
                    <div class="list-item" key={p["id"].text()} onclick={move |_: MouseEvent| spawn(edit(q.clone()))}>
                        {avatar(p, "")}
                        <div class="grow"><div class="title-s">{p["name"].text()}</div>
                            <div class="meta">{if a.n > 0 { format!("⌀ {} · {} {}", fmt1(a.avg), a.n, t("stats.matchesShort")) } else { t("players.noGames").into() }}</div></div>
                        {icon("edit")}
                    </div>
                }
            };
            html! {
                <div class="stack s">
                    if st["players"].is_empty() { <div class="body-m muted" style="padding:8px 4px">{t("players.emptyDb")}</div> } else { <div class="list">{ for st["players"].a().iter().map(row) }</div> }
                    <div>{btn("tonal", "person_add", t("players.add"), || spawn(async { drop(new_player().await) }))}</div>
                </div>
            }
        }
    })
}
