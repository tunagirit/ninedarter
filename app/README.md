# ninedarter in Rust

The whole app in `../js/`, rewritten in Rust and compiled to WebAssembly. The JavaScript version stays the reference; nothing in it was changed.
[CHECKLIST.md](CHECKLIST.md) says what is ported and what has been checked. **The screens have not been opened in a browser yet.**

## Build

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131
app/build.sh          # the site in app/dist; --fast skips wasm-opt
```

`app/dist` is a folder of plain files that uses relative addresses only, so it is meant to work under any path, such as `/ninedarter/`.
`index.html` and `sw.js` are made from the ones of the JavaScript version (`tools/site.mjs`), and `css/`, `fonts/`, `icons/` are copied as they are.

## Parts

| Folder | What |
|---|---|
| `core/` | Rules, bots, training games, statistics, texts, saved data. No browser needed. |
| `vision/` | Finds the board and the darts. Uses the files of `../vision/src` directly. |
| `web/` | Everything that needs a browser: screens, sound, online play, camera, cloud, hooks of the installed apps. |
| `tests/` | Ask the JavaScript and the Rust version the same questions and compare the answers. |

## Tests

```bash
cd app
cargo test --release -p nd-core -p nd-vision
cargo build --release -p nd-core --features compare && node tests/compare.mjs 2500 1
```

The last number is the seed of the random games. `tests/compare-cam.mjs` does the same for the camera; its first lines say how to build what it needs.

## Why Yew

A one-button page, after `wasm-bindgen` and `wasm-opt -Oz`:

| | wasm | wasm, gzip | JS glue |
|---|---|---|---|
| **Yew 0.23** | 119 KB | 51 KB | 28 KB |
| Dioxus 0.7 | 272 KB | 119 KB | 55 KB |

Yew is also close to Preact (a virtual DOM and components), so each screen could be ported line by line and compared with its original.

## Size and speed against the JavaScript version (1.2.11)

| | JavaScript | Rust |
|---|---|---|
| Code to download, gzip, without `vendor/supabase.js` (29 KB in both) | 249 KB in about 50 files | 672 KB in 2 files |
| Working out an X01 match of 60 visits | 2.3 µs | 10.5 µs |
| Working out a cricket match of 60 visits | 6.4 µs | 18.3 µs |

The times are from node (`tests/speed.mjs`); the Rust code is built for size. Neither can be felt.
Finding darts is the same Rust code in both versions. The time to start has not been measured.

## How a screen is written

One component, `View`, carries everything that has state (`web/src/view.rs`):

```rust
view("history", |c: Cx| {
    c.store();                    // draw again when the saved data changes
    let filter = c.sig("all");    // a value of this screen; setting it draws again
    move || html! { .. }          // draws
})
```

The outer part runs once, when the piece appears; the inner part runs at every drawing.
So whatever can change has to be in the key, in the saved data or in a `Sig`: a value captured by the outer part stays as it was.
Pieces without state are plain functions that return `Html`. Dialogs are `open_dialog(..).await`.

## What is still JavaScript, and why

| File | Why |
|---|---|
| `sw.js` | Browsers accept only JavaScript as a service worker. |
| `ninedarter.js` | Made by `wasm-bindgen`: loads the wasm and connects it to the browser. |
| Scripts in `index.html` | Set theme and size before the first drawing, and run the start animation while the wasm loads. |
| `vendor/supabase.js` | The official client for accounts and online play. Called from `web/src/cloud.rs`. |

## Good to know

- Saved data uses the same key and format as the JavaScript version (`ninedarter:v1`).
- Address and public key of the server are read from `../js/config.js` at build time, so there is one place for them.
- Both service workers delete caches they do not know. Served from the same origin, the two versions delete each other's offline copy.
- Vibration: two patterns (a dart fell out, training pictures saved) are one single pulse here.
- The Android and desktop builds copy the JavaScript site and read the version from `js/main.js`; they would have to take `app/dist` instead.
