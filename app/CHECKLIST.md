# Checklist

Everything is ported. **Compared** means: the same input or the same taps in the JavaScript and the Rust version gave the same result.

## Rules and data

| Part | State |
|---|---|
| X01, cricket (all modes), teams, legs and sets, bull-off | Compared: thousands of random games |
| Training: around the clock, Bob's 27, checkout, 121, doubles, Shanghai | Compared |
| Bots (same random numbers), checkout routes, board geometry | Compared |
| Statistics, texts in both languages, number format, version order | Compared |
| Saved data | Compared: 200 random saved states, and the same data opened in turn by both versions in a browser |
| Online rules: settings, throws, undo, order of the log | Compared |
| Matches and photos from the server (untrusted) | Compared, broken data included |
| Board and dart detection | Compared with the wasm of the JavaScript version |

## Screens

Compared in Chromium: page, picture, saved data, speech and vibration calls.

| Screen | Phone and desktop, light and dark, both languages | Phone light Turkish, desktop dark English |
|---|---|---|
| Home, paused matches | x | |
| Match setup, players, starter (random, bull-off) | x | |
| Result, leg table, chart, map of doubles, rematch | x | |
| Profile, sign in form, country, picture, friends | x | |
| Statistics, history, settings | x | |
| Arena, messages, notifications, page of a friend | x | |
| Game: X01, cricket, six training games, dialogs, undo, bots | | x |
| Training the board, camera screens, online page | | x |

Together: an online match with undo and a camera link, old against new in both directions, through a stand-in for the server.

## Differences on purpose

- Adding a new player in the player list keeps what was already picked, and picks the new one. The JavaScript version loses the choice.
- The page of a friend shows the country in the language of the app at once. The JavaScript version can show it in Turkish first.

## Not tried

- A real camera and real darts (a drawn board with darts works: found, scored, bust, finish, also from a second phone), a real phone, Safari and Firefox
- The real server: signing in and up, friends, messages, live video between two networks
- Voice by ear, vibration by hand
- The Android and desktop apps with this version, and their updates
