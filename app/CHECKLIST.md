# Checklist

- **Compared**: the same input to the JavaScript and the Rust version, same answer.
- **Compiles**: written and builds, but never run. Expect mistakes.

## Rules and data

| Part | State |
|---|---|
| X01, cricket (all modes), teams, legs and sets, bull-off | Compared: thousands of random games |
| Training: around the clock, Bob's 27, checkout, 121, doubles, Shanghai | Compared |
| Bots (same random numbers), checkout routes, board geometry | Compared |
| Statistics of matches and players | X01 totals compared; the statistics screen itself only compiles |
| Texts, Turkish and English | Compared: every text |
| Number format, version order | Compared |
| Saved data | Compared: loading 200 random saved states gives the same data, unknown fields are kept. Not tried in a browser |
| Online rules: settings, throws, undo, order of the log | Compared |
| Matches and photos from the server (untrusted) | Compared, broken data included |
| Board and dart detection | Compared with the wasm of the JavaScript version |

## Screens

| Screen | State |
|---|---|
| Home, paused matches | Compiles |
| Match setup, players, starter (random, bull-off) | Compiles |
| Game: X01, cricket, six training games, dialogs, undo, bots | Compiles |
| Result, leg table, average chart, map of doubles, rematch | Compiles |
| Profile, sign in and up, password, country, picture, friends | Compiles |
| Statistics, history | Compiles |
| Settings, backup, reset, app updates | Compiles |
| Messages, notifications, page of a friend | Compiles |
| Training the board | Compiles |
| Arena, online play, live video | Compiles |
| Camera scoring, setup of the camera, phone as camera | Compiles |

## Browser parts

| Part | State |
|---|---|
| Voice, vibration, start animation, confetti | Compiles |
| Offline copy (service worker) | List of files is made by the build; not tried |
| Hooks of the Android and desktop apps | Compiles |

## Not done

- Opening the app in a browser and comparing each screen with the JavaScript version (phone and desktop, dark and light, both languages)
- The same saved data opened in both versions in a browser, in both directions
- A match and a camera link between the old and the new version, with a local stand-in for the server
- Offline start, and the site under `/ninedarter/`
- Start time and speed
