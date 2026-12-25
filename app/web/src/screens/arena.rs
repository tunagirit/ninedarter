//! Arena: online play and tournament mode (coming soon)
use crate::js::go;
use crate::ui::*;
use nd_core::i18n::{t, tv};
use yew::prelude::*;

const ITEMS: [(&str, &str, &str, &str); 2] = [("tournament", "emoji_events", "cookie", "c-primary"), ("online", "public", "clover", "c-tertiary")];

pub fn arena() -> Html {
    let card = |&(id, ic, sh, colour): &(&'static str, &str, &str, &str)| {
        let name = t(&format!("arena.{id}"));
        let online = id == "online";
        let onclick = move |_: MouseEvent| {
            haptic(12);
            if online {
                go("#/online");
            } else {
                snack(tv("arena.soonSnack", &[("name", &name)]));
            }
        };
        html! {
            <button class={format!("arena-card {colour}")} key={id} {onclick}>
                <span class="arena-deco">{shape(sh, "", "")}</span>
                <span class="arena-icon">{icon_s(ic, 56)}</span>
                <span class="arena-title">{name}</span>
                <span class="arena-sub">{t(&format!("arena.{id}.desc"))}</span>
                <span class="arena-soon">{icon_s(if online { "play_arrow" } else { "schedule" }, 18)}{" "}{t(if online { "arena.enter" } else { "arena.soon" })}</span>
            </button>
        }
    };
    html! { <div class="screen-enter arena-screen">{top_bar(t("nav.arena"), "", Html::default())}<div class="arena-split">{ for ITEMS.iter().map(card) }</div></div> }
}
