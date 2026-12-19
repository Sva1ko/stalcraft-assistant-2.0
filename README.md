# STALCRAFT Assistant RU — Reborn (Rust)

Native Windows desktop application built with Rust + egui + SQLite. No Python, Node.js or embedded browser runtime is used by the app.

## Features in this starter release
- Local item catalogue with search and category filtering.
- Catalogue refresh from the community STALCRAFT Wiki JSON listing.
- Community map opened in the system browser.
- Local user markers stored in SQLite.
- Manual auction-price journal (no fabricated live prices; an authenticated/public market API has not been verified).
- Loot split calculator.
- Optional Windows voice assistant named Vasiliy: wake phrase, Russian spoken loot-splitting commands, and spoken results.
- Dark STALZONE-inspired visual theme and custom Windows icon.

## Windows installer
Push to GitHub or run **Actions → Build STALCRAFT Assistant RU (Rust) → Run workflow**. The Windows runner compiles the native app and creates `STALCRAFT-Assistant-RU-Setup.exe` using Inno Setup. Download it from the workflow's Artifacts section.

## Local development
Install Rust stable and run `cargo run`. On Windows, the build script embeds the application icon in the executable.

## Data and privacy
The SQLite database is stored under `%APPDATA%/STALCRAFT Assistant RU/assistant.db`. Item catalogue refresh requires internet. Markers and manually entered prices remain local.

## Voice assistant (Vasiliy)
- Start listening from the Overview or Calculator page, say “Василий”, then give a command such as “раздели пятьсот тысяч на четыре человека”.
- Uses Windows System.Speech; Russian speech recognition and a Russian text-to-speech voice must be installed in Windows. Microphone access is required. If the Russian recognizer is missing, Windows will report that voice recognition is unavailable; the calculator remains usable manually.
- Listening stops when the user presses the stop button or closes the app.

## Current limitations
- The map is launched in the default browser; a native in-app map SDK has not been integrated.
- Auction prices are entered manually until a documented, reliable RU market API is confirmed.
- Search locations for items are notes, not verified farm recommendations.
