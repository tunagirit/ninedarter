# ninedarter in Rust

The live app since v1.2.12: the site, the Android app and the desktop apps all use it. It was ported from the JavaScript version in `../js/`, which stays as the reference for the tests.
[CHECKLIST.md](CHECKLIST.md) says what is ported and what has been checked. It has not been tried with a real camera, on a real phone, or against the real server.

## Build

```bash
rustup target add wasm32-unknown-unknown
app/build.sh          # the site in app/dist; --fast skips wasm-opt
```

`app/dist` is a folder of plain files that uses relative addresses only, so it works under any path; it was tested under `/ninedarter/`.
The made files (`index.html`, `sw.js`, `ninedarter.js`, `ninedarter_bg.wasm`) are also copied to the top of the repository and committed: GitHub Pages serves them from there.
`index.html` and `sw.js` are made from `page/` (`tools/site.mjs`), and `css/`, `fonts/`, `icons/` are copied as they are.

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

These open both versions in Chromium (Playwright has to be installed) and need `./build.sh` first. Nothing leaves the computer: every other address is blocked.

| | |
|---|---|
| `node tests/compare-web.mjs [part of a name]` | Presses the same buttons in both and compares page, picture, saved data, speech and vibration. `--all` takes phone and desktop, light and dark, both languages; `--shots` keeps the pictures in `target/compare`; `FRESH=1` also lists elements that are made anew |
| `node tests/cross.mjs` | An online match and a camera link between the two versions. `tests/standin.mjs` plays the server, following `../supabase/schema.sql` |
| `node tests/use.mjs` | Uses the app like a player: a match from an empty device, the other games, backup and restore, and a 301 leg scored by the camera looking at a drawn board |
| `node tests/caller.mjs` | The recorded referees (Turkish and English): the right clips in the right order, the device's voice as fallback, use without a network |
| `node tests/site.mjs` | Opening without a network, the same saved data in both versions, time to start |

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
Finding darts is the same Rust code in both versions.

Time until the first screen, middle of 7 runs in Chromium with a local server (`tests/site.mjs`):

| | JavaScript | Rust |
|---|---|---|
| Fast computer, first visit | 91 ms | 70 ms |
| Fast computer, later | 95 ms | 57 ms |
| Imitated phone (processor 4 times slower, 10 Mbit/s), first visit | 0.86 s | 1.16 s |
| Imitated phone, later | 210 ms | 169 ms |
| Downloaded at the first visit, everything together | 0.8 MB | 1.2 to 1.3 MB |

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
An `Option` or a list as one of several children changes their number, and Yew then makes the children *before* it anew (a text field loses the focus): use `unwrap_or_default()`.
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
- `sw.js` deletes the offline copy of the JavaScript version; the saved data stays.
- The version number is in `web/Cargo.toml`; the Android and desktop builds read it there and copy the page with `../desktop/web.mjs`.
