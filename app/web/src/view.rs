//! One Yew component carries every screen, dialog and other piece with a memory of its own.
//!
//! `view(key, |c| { ...; move || html! { ... } })`: the outer part runs once, when the piece appears; the inner part draws
//! and runs again whenever a `Sig` made with `c.sig` changes or something it listens to (`c.store()`, `c.on(..)`) speaks up.
//! What the outer part was given does not change later: whatever can change belongs in the key, the store or a `Sig`.
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use yew::html::Scope;
use yew::prelude::*;

type Draw = Box<dyn Fn() -> Html>;
type Make = Rc<RefCell<Option<Box<dyn FnOnce(Cx) -> Draw>>>>;
#[derive(Properties, Clone)]
pub struct Props {
    make: Make,
}
impl PartialEq for Props {
    fn eq(&self, _: &Self) -> bool {
        false // drawn again together with its parent
    }
}
pub struct View {
    cx: Cx,
    draw: Draw,
}
impl Component for View {
    type Message = ();
    type Properties = Props;
    fn create(ctx: &Context<Self>) -> Self {
        let cx: Cx = Box::leak(Box::default());
        cx.link.replace(Some(ctx.link().clone()));
        let make = ctx.props().make.borrow_mut().take();
        View { cx, draw: make.map_or_else(|| Box::new(Html::default) as Draw, |f| f(cx)) }
    }
    fn update(&mut self, _: &Context<Self>, _: ()) -> bool {
        true
    }
    fn view(&self, _: &Context<Self>) -> Html {
        (self.draw)()
    }
    fn rendered(&mut self, _: &Context<Self>, _: bool) {
        let l = self.cx.after.borrow().clone();
        l.iter().for_each(|f| f());
    }
    fn destroy(&mut self, _: &Context<Self>) {
        self.cx.link.replace(None);
        self.cx.after.take();
        let l = self.cx.end.take();
        l.into_iter().for_each(|f| f());
    }
}
/// A piece with a memory. Another key means another piece: it starts anew.
pub fn view<D: Fn() -> Html + 'static>(key: impl Into<yew::virtual_dom::Key>, make: impl FnOnce(Cx) -> D + 'static) -> Html {
    let make: Make = Rc::new(RefCell::new(Some(Box::new(move |c| Box::new(make(c)) as Draw))));
    html! { <View key={key.into()} {make} /> }
}

/// The life of one piece. A few bytes of it stay behind when it is gone, so that handles are plain copies.
#[derive(Default)]
pub struct Life {
    link: RefCell<Option<Scope<View>>>,
    after: RefCell<Vec<Rc<dyn Fn()>>>,
    end: RefCell<Vec<Box<dyn FnOnce()>>>,
}
pub type Cx = &'static Life;
impl Life {
    pub fn alive(&self) -> bool {
        self.link.borrow().is_some()
    }
    /// Draw again.
    pub fn draw(&self) {
        if let Some(l) = &*self.link.borrow() {
            l.send_message(());
        }
    }
    /// A value; changing it draws the piece again.
    pub fn sig<T: 'static>(&'static self, v: T) -> Sig<T> {
        Sig { cell: Box::leak(Box::new(RefCell::new(v))), cx: self }
    }
    /// Run when the piece goes away.
    pub fn end(&self, f: impl FnOnce() + 'static) {
        self.end.borrow_mut().push(Box::new(f));
    }
    /// Run after every drawing.
    pub fn after(&self, f: impl Fn() + 'static) {
        self.after.borrow_mut().push(Rc::new(f));
    }
    /// Run `f` after a drawing when `of()` differs from last time, and once at the start.
    pub fn watch<T: PartialEq + 'static>(&self, of: impl Fn() -> T + 'static, f: impl Fn(&T) + 'static) {
        let last = RefCell::new(None);
        self.after(move || {
            let now = Some(of());
            if *last.borrow() != now {
                last.replace(now);
                let v = last.borrow();
                if let Some(v) = &*v {
                    f(v);
                }
            }
        });
    }
    /// Draw again when the saved data changes.
    pub fn store(&'static self) {
        let id = nd_core::state::subscribe(move || self.draw());
        self.end(move || nd_core::state::unsubscribe(id));
    }
    /// Draw again when this topic speaks up.
    pub fn on(&'static self, topic: &'static std::thread::LocalKey<Topic>) {
        self.hear(topic, move |()| self.draw());
    }
    /// Run `f` with the news of this wire as long as the piece lives.
    pub fn hear<T>(&self, wire: &'static std::thread::LocalKey<Wire<T>>, f: impl Fn(&T) + 'static) {
        let id = wire.with(|t| t.join(f));
        self.end(move || wire.with(|t| t.leave(id)));
    }
    /// Listen to a browser event as long as the piece lives.
    pub fn listen(&self, target: &web_sys::EventTarget, name: &'static str, f: impl FnMut(web_sys::Event) + 'static) {
        self.end(listen(target, name, f));
    }
    /// A clock that is stopped when the piece goes away
    pub fn timer(&'static self) -> Timer {
        let t = Timer(Box::leak(Box::default()));
        self.end(move || t.stop());
        t
    }
    pub fn every(&'static self, ms: i32, f: impl Fn() + 'static) {
        let id = every(ms, f);
        self.end(move || stop_every(id));
    }
}

/// A value that belongs to a piece. Copy it freely into closures.
pub struct Sig<T: 'static> {
    cell: &'static RefCell<T>,
    cx: Cx,
}
impl<T> Clone for Sig<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Sig<T> {}
impl<T> Sig<T> {
    pub fn set(&self, v: T) {
        let old = self.cell.replace(v);
        drop(old);
        self.cx.draw();
    }
    /// Change without drawing
    pub fn put(&self, v: T) {
        self.cell.replace(v);
    }
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.cell.borrow())
    }
    pub fn upd<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let r = f(&mut self.cell.borrow_mut());
        self.cx.draw();
        r
    }
}
impl<T: Clone> Sig<T> {
    pub fn get(&self) -> T {
        self.cell.borrow().clone()
    }
}

/// News from outside the saved data, for whoever listens
pub struct Wire<T: 'static> {
    n: Cell<u32>,
    l: RefCell<Vec<(u32, Rc<dyn Fn(&T)>)>>,
}
/// News without details: "something changed, draw again"
pub type Topic = Wire<()>;
impl<T> Default for Wire<T> {
    fn default() -> Self {
        Wire { n: Cell::new(0), l: RefCell::new(vec![]) }
    }
}
impl<T> Wire<T> {
    pub fn join(&self, f: impl Fn(&T) + 'static) -> u32 {
        self.n.set(self.n.get() + 1);
        self.l.borrow_mut().push((self.n.get(), Rc::new(f)));
        self.n.get()
    }
    pub fn leave(&self, id: u32) {
        self.l.borrow_mut().retain(|x| x.0 != id);
    }
    pub fn heard(&self) -> bool {
        !self.l.borrow().is_empty()
    }
    fn all(&self) -> Vec<Rc<dyn Fn(&T)>> {
        self.l.borrow().iter().map(|x| x.1.clone()).collect()
    }
}
pub fn say<T>(wire: &'static std::thread::LocalKey<Wire<T>>, news: &T) {
    wire.with(Wire::all).iter().for_each(|f| f(news));
}
pub fn tell(topic: &'static std::thread::LocalKey<Topic>) {
    say(topic, &());
}

// ---------- browser: events and time ----------
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = setTimeout)]
    fn set_timeout(f: &JsValue, ms: i32) -> i32;
    #[wasm_bindgen(js_name = clearTimeout)]
    fn clear_timeout(id: i32);
    #[wasm_bindgen(js_name = setInterval)]
    fn set_interval(f: &JsValue, ms: i32) -> i32;
    #[wasm_bindgen(js_name = clearInterval)]
    fn clear_interval(id: i32);
}
pub fn later(ms: i32, f: impl FnOnce() + 'static) -> i32 {
    set_timeout(&Closure::once_into_js(f), ms)
}
pub fn stop_later(id: i32) {
    clear_timeout(id);
}
thread_local!(static CLOCKS: RefCell<Vec<(i32, Box<dyn Any>)>> = const { RefCell::new(vec![]) });
pub fn every(ms: i32, f: impl Fn() + 'static) -> i32 {
    let c = Closure::<dyn Fn()>::new(f);
    let id = set_interval(c.as_ref().unchecked_ref::<JsValue>(), ms);
    CLOCKS.with_borrow_mut(|l| l.push((id, Box::new(c))));
    id
}
pub fn stop_every(id: i32) {
    clear_interval(id);
    // the clock may be stopping itself: let it finish first
    later(0, move || CLOCKS.with_borrow_mut(|l| l.retain(|x| x.0 != id)));
}
/// Wait
pub async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |ok, _| {
        set_timeout(&ok, ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}
/// Listen to an event; the answer stops it.
pub fn listen(target: &web_sys::EventTarget, name: &'static str, f: impl FnMut(web_sys::Event) + 'static) -> impl FnOnce() + 'static {
    let (c, target) = (Closure::<dyn FnMut(web_sys::Event)>::new(f), target.clone());
    let _ = target.add_event_listener_with_callback(name, c.as_ref().unchecked_ref());
    move || {
        let _ = target.remove_event_listener_with_callback(name, c.as_ref().unchecked_ref());
        later(0, move || drop(c));
    }
}
/// Listen for as long as the page is open.
pub fn listen_always(target: &web_sys::EventTarget, name: &'static str, f: impl FnMut(web_sys::Event) + 'static) {
    std::mem::forget(listen(target, name, f));
}

/// One clock of a piece: setting it again replaces what was planned.
#[derive(Clone, Copy)]
pub struct Timer(&'static Cell<i32>);
impl Timer {
    pub fn set(&self, ms: i32, f: impl FnOnce() + 'static) {
        self.stop();
        let me = *self;
        self.0.set(later(ms, move || {
            me.0.set(0);
            f();
        }));
    }
    pub fn stop(&self) {
        let id = self.0.replace(0);
        if id != 0 {
            clear_timeout(id);
        }
    }
    pub fn runs(&self) -> bool {
        self.0.get() != 0
    }
}

/// `with!(a, b; move || ...)`: the closure gets its own a and b.
macro_rules! with {
    ($($v:ident),+; $f:expr) => {{ $(let $v = $v.clone();)+ $f }};
}
