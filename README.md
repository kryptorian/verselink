# VerseLink

> **Unofficial community tool, made by TCF.** VerseLink is independent. It is not endorsed, supported or
> affiliated with Roberts Space Industries (RSI) or Cloud Imperium Games. It is free and non-commercial.

A second-screen dashboard for Star Citizen, written in Rust. A Windows desktop app (Tauri)
reads the game's telemetry through the official SDK crates and shows four pages. The same pages
are also served at http://127.0.0.1:8642/ so you can open them in a browser or on a second screen.

* **Quantum trip** (`/trip/`): point A to point B with live progress, ETA, arrival time,
  remaining and total distance and speed; ship status; the tracked contract and its current
  objective; your location, jurisdiction and recent jumps.
* **Engineering** (`/engineering/`): a flat top-down ship schematic (generic outline, no rotation) with the
  shield ring lit per face (1, 2 or 4 faces, as the ship reports: front, back, left, right), subsystems coloured by their warning lights, doors, gear and
  lights shown; a "needs attention" list; all warning lights; weapons and countermeasures;
  what you're doing (mining, salvaging, scanning, combat, quantum…); and control buttons.
* **Vitals** (`/vitals/`): health, blood oxygen, food, water and body temperature with
  estimated time to empty (worked out from the trend; the game publishes no drain rates),
  heart rate and environment. Stays on your PC.
* **Squad** (`/org/`): host or join a squad session and see each other's status live, and/or
  post it to Discord (below). Type or pick what you're doing (activity, condition, meet-at place, note, who you're looking for)
  and post it to your org's Discord channel through a webhook. It never uses game data, only
  what you type: the SDK licence (§5) keeps telemetry on your PC and only allows sending it
  elsewhere where RSI's docs expressly permit it, which they currently don't. The webhook URL is
  stored in `config.json` in your settings folder (`%APPDATA%\sc-telemetry-dashboard` on Windows). Mentions are disabled, so a
  post can't ping @everyone.

* **Black box** (`/gallery/`): the last minute before a death, crash, lost ship or heavy damage,
  saved on your PC and played back like a video, beside your own NVIDIA, AMD or Game Bar clip.
* **Kill words** (`/copilot/`, off by default): while a contract is tracked, the copilot listens for
  the player's own words ("splash one"), counts each as a kill and says something short. Everything
  else is ignored. The sound never leaves the PC.
* **Roleplay cards** (`/copilot/#roleplay`, off by default): an overlay card with something to say on
  the radio, written from the ship's own values: a report, a call for support or an order, for a
  soldier, smuggler, rescue pilot, hauler, explorer or a character the player describes. The player
  reads it aloud; nothing is sent to anyone. All lines are in `crates/core/src/roleplay_lines.txt`.
  With the local AI, Gemma can vary the wording (checked against the original line) and write
  sayings for a described character.
* **Montage** (`/gallery/montage/`): the called kills cut out of the recorder's clips and joined into
  one video, with streak words, a counter and the player's own music. Made in the page, saved on the PC.
* **Earnings and ship logbook** (`/stats/`): aUEC per hour by ship and contract; hours, jumps and
  deaths per ship.
* **Copilot** (`/copilot/`): spoken alerts, voice commands and a local AI (details below), and
  playlists of your own music files that play when you choose (low flying, quantum travel, on foot).
* **Recap** (`/recap/`): each play session, saved on your PC: time played, aUEC earned, quantum
  jumps and distance, distance flown (estimated from speed), times under fire, downs and deaths,
  contracts, and performance (FPS, server FPS, ping, VRAM). The local AI can write it up.
* **Overlays** (`/overlay/`): OBS browser sources with a transparent background: session stats,
  performance, ship, an alert ticker and an animated copilot that shows its answers.
* **About** (`/about/`): what the app does, its limits, and what data goes where.

### Copilot

* **Spoken alerts** for taking fire (once per fight), missiles, low shield faces, hull, quantum
  departure and arrival, vitals, helmet and air, G-force, a pre-flight check and server lag. Every
  text can be changed or switched off on the Copilot page, and "When" beside an alert sets the values
  it reacts to, how long they must last and how often it speaks. Alerts only speak; they never
  press anything. The desktop app speaks with your Windows voices; a browser can too if you tick
  "Also speak in this browser".
* **Voice commands** (desktop app): press the push-to-talk key (default **F9**, change it on the
  Copilot page) and say one phrase, like "gear down", "lights", "stealth mode", "status report"
  or "time to arrival". Your own words work too ("enable my lights", "could you open my doors"). If it
  isn't clear, nothing is pressed and up to three commands are listed: say the number or click one. The full list is on the Copilot page; you can also type a phrase there
  to try it. One phrase sends at most one documented game action, and the copilot says what
  the game answered. Phrases that name a state do nothing if it's already that way. Speech
  recognition is the offline one built into Windows, limited to the phrase list. Windows needs
  an English speech language (Settings › Time & language › Speech) and microphone access for
  desktop apps (Settings › Privacy & security › Microphone).
* **Local AI** (optional): on the Copilot page, download Qwen3.5 0.8B (about 560 MB with the
  engine) or Gemma 4 E2B (2.6 GB). They run in a separate, hidden llama.cpp program on this PC, on
  the processor or the graphics card, and unload after 5 minutes without a question. A live
  readout shows tokens per second and the video memory, memory, graphics card and processor it
  uses. With "Talk to it" on, push-to-talk also takes questions: Moonshine writes them down, the AI
  answers, and the copilot's voice says it. Speech that sounds like a question never presses
  anything, and answers are never read as commands. Ask for something in words the app doesn't know
  ("it's too dark out there") and the AI looks for the command you mean; it is sent only after you
  say yes or click it. Instead of the built-in AI you can use
  [Ollama](https://ollama.com) on this PC or another PC on your home network. Internet AI services
  are refused: the licence keeps telemetry on your own devices (§5).

### OBS overlays

On the Overlays page, pick what each overlay shows and copy its link. In OBS: Sources › + ›
Browser, paste the link and use the size shown. The links (`http://127.0.0.1:8642/obs/ship`) stay the same: what
an overlay shows is kept in `obs.json` in the data folder, and the port can be changed on that page. **OBS scene: one source** puts
several overlays in one source (`/obs/scene`). A scene, and the overlays
over the game, can have other places for each ship and on foot; cockpit pictures for arranging are in `cockpits` in the data folder. Performance figures need **Game Telemetry Debug
Info** on in the game (console: `server.game.telemetry.debug.displayinfo 1`). The shard name is
off by default because it helps stream snipers. The licence doesn't mention streaming;
overlays show only your own data, but if you stream publicly, ask RSI's developer contact to
confirm.

### Squad sessions

Everything is local until you share. To play together:

1. **Host:** on the Squad page, enter your handle and a session name, tick the networks your friends
   connect over (Tailscale, or your home network), and click **Host session**. You get an 8-letter join
   code and the addresses friends can use. The app opens port **8643** for the squad list only, and only on
   those networks (Windows may ask to allow it through the firewall). The dashboard, telemetry and game
   controls stay on the local-only port 8642.
2. **Join:** friends enter the host's address and the code, then **Join**, and wait until the host presses
   **Let in**. The host can switch that question off, close the session to new people or make a new code.
   After five wrong codes an address is blocked for ten minutes.
3. Everyone shares a status (activity, condition such as "Need medic", meet at, note, looking for).
   You pick the condition yourself; the app never fills it in from your vitals. The host can remove people; anyone
   not seen for 3 minutes shows as away. Stopping the host ends the session.

Over the internet, the safest way is your own relay (see [relay/](relay/)): a small program on your free Cloudflare
account. Host and members connect outward to it, so no port is opened and nobody sees anybody's address, and what
passes is encrypted between the apps (Noise protocol, `crates/core/src/squad/relay.rs`). Friends join with an invite link.

Without a relay, everyone can install
[Tailscale](https://tailscale.com) and use the host's Tailscale address (100.x.x.x:8643),
which is encrypted and needs no port forwarding. Forwarding port 8643 on your router doesn't work:
callers straight from the internet are turned away, because that way isn't encrypted. Only typed status is ever
shared; telemetry never leaves your PC (SDK licence §5).

### Control buttons

All documented actions, grouped: ship (doors, locks, lights, gear, VTOL, transform, night
vision, radar ping, operator mode), power and modes (all power, engines, shields, weapons, SCM,
stealth), flight assists (IFCS toggles) and weapon settings. There are no presets: the
licence forbids macros, so one press is always one action. Each press sends one documented game action through the
SDK's `TriggerGameAction`. Nothing is ever pressed automatically, as the SDK licence requires.
They only work when **Options › Comms, FOIP, VR & Head Tracking › Game Telemetry Actions** is
Yes, and only for actions the game offers in your current seat. There is no repair or
"fix all" action in the API.

**Cargo:** the telemetry API has no cargo or inventory fields. For hauling, the tracked
contract's objective text (for example "Deliver 12/32 SCU of …") is the closest data
available, so the trip page shows that.

Unofficial fan tool, not endorsed by or affiliated with RSI or Cloud Imperium Games.

## What the telemetry gives

The official telemetry API (SDK 5.0.4, schema `sc.game.telemetry.v1`) has no XYZ coordinates
and no cargo data. The page uses:

| Data | Proto field |
|---|---|
| Named location: system › planet › moon › place, jurisdiction, armistice | `actor.state.location` |
| Quantum state, destination, ETA, remaining distance | `vehicle.state.quantum_travel` |
| Speed, fuel, quantum fuel | `vehicle.state.flight.instruments` |
| Hull, shields, power, warning lights, master mode | `vehicle.state` |
| Tracked contract and objective | `actor.state.tracked_contract` |
| Weapons, countermeasures | `weapons` |
| Activity (mining, salvage, scanning…) | `actor.state.operator_mode`, `locomotion` |

Not in the API: cargo, per-component damage, who killed whom or damage dealt, and other
players' data. The SDK licence also requires keeping telemetry on your own PC (no sharing
or pooling across players), so features like tracking org members can't use telemetry.

Trip progress is 1 − remaining / starting distance. Finished jumps are kept in the browser.

## Tray icon and updates

* **Tray icon** (desktop app): status in the tooltip and right-click menu (game connection, ship,
  location, session time and deaths, update available), Open dashboard, Version and updates, Quit.
  Closing the window keeps the app in the tray.
* **One copy at a time** (desktop app, `crates/core/src/single.rs`): a second start asks whether to show the running
  copy or to close it and start this one. The command-line `scdash` doesn't count as a copy.
* **Updates**: About › Version and updates. Paste the link of a GitHub repository (its releases are read,
  with GitHub's own sha256) or the address of a `latest.json`; the app checks it
  at start and every 6 hours and installs only when the player presses Update now (download,
  sha256 check, replace files next to the exe, restart). Make a `latest.json` for a new zip with
  `scdash --make-update-manifest ZIP VERSION URL [NOTES]` and post both, for example as assets of
  a GitHub release; then `https://github.com/OWNER/REPO/releases/latest/download/latest.json`
  always points to the newest one. Players can also drop a downloaded zip in Downloads and use
  "Update from a downloaded zip"; every release zip must contain a `version.txt`.
* **Portable Windows zip** can be cross-built on Linux: `rustup target add x86_64-pc-windows-gnu`,
  install `gcc-mingw-w64-x86-64`, then
  `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc cargo build --release --target x86_64-pc-windows-gnu -p scdash -p sc-telemetry-dashboard`
  and ship the two exes with `WebView2Loader.dll`.

## Install (Windows)

Download the installer from the GitHub Actions run (see "Build it" below) and run
`VerseLink_x.y.z_x64-setup.exe` (or the `.msi`). Start **VerseLink**
from the Start menu. Windows may ask to allow it through the firewall the first time you host a
squad session.

### Live with the game

1. In Star Citizen: **Options › Comms, FOIP, VR & Head Tracking**, set **Game Telemetry** to
   **Yes** (and **Game Telemetry Actions** to Yes for the control buttons), then click
   **Game Telemetry Passphrase** to copy it.
2. Open the app and paste the passphrase when asked. It is never logged. Tick **Remember on this
   PC** to have it saved encrypted for your account (DPAPI on Windows, `systemd-creds --user` on Linux with
   systemd 256 or newer; `passphrase.bin` in the data folder) and used at the next start; forget it on the About page. You can also set the environment variable `SC_TELEMETRY_PASSPHRASE`.
3. The app reconnects by itself if the game restarts. If you regenerate the passphrase in game,
   it asks for the new one.

Demo without the game: start the app with `--mock`, or set `SCDASH_MOCK=1`.

## Build it

### On GitHub (no setup on your PC)

Push this folder to a GitHub repository, open **Actions › Windows build › Run workflow**, and
download the `sc-telemetry-dashboard-windows` artifact when it finishes. It holds the setup
`.exe`, the `.msi` and the command-line `scdash.exe`. The workflow also runs the tests.

### On your Windows PC

1. Install Rust from https://rustup.rs (it offers the Visual Studio C++ build tools; accept).
2. Install protoc: `winget install protobuf` (then open a new terminal).
3. `cargo install tauri-cli --version "^2" --locked`
4. In this folder: `cargo tauri build`. The installers land in `target\release\bundle\`.

For development: `cargo tauri dev` runs the app, `cargo run -p scdash -- --mock` runs the
server alone (open http://127.0.0.1:8642/), and `cargo test --workspace` runs the tests,
including a live-mode test against the SDK's own fake game server.

### Command-line version (`scdash`)

| Command | What it does |
|---|---|
| `scdash` | Live: connects to the game at 127.0.0.1:2942. |
| `scdash --mock` | Scripted 4-minute loop: Lorville → QT to Daymar → taking hits on descent → outpost → Seraphim Station → Pyro Gateway → jump → Ruin Station. The control buttons work against the mock ship. Add `--speed 4` or `--start 25` (seconds in). |
| `scdash --record my-flight.jsonl` | Live, and saves every frame to a file. |
| `scdash --replay my-flight.jsonl` | Replays a recording (also reads SDK capture files). Add `--speed 2` or `--no-loop`. |

Other options: `--port 8642`, `--game 127.0.0.1:2942`, `--host 0.0.0.0` (to open it on a
tablet on your home network; only do this on a network you trust).

## Support and privacy contact

For help, bug reports or questions about your data, contact TCF on Discord: https://discord.gg/vxsgeQX8D

## Files

```
crates/core/        the backend (Rust): game connection via the SDK's sc-telemetry-client,
                    frames to JSON, mock journey, replay/record, local web server (axum) with
                    the pages built in, squad sessions and Discord posts (typed status only)
crates/cli/         scdash, the command-line version
crates/winvoice/    offline Windows speech recognition (phrase list) and voices
src-tauri/          the Windows desktop app (Tauri 2): starts the backend and opens a window
web/trip/           quantum trip page
web/engineering/    engineering page and 2D ship schematic
web/vitals/         vitals page
web/org/            squad and org status page
web/command/        squad command screen: support calls, who said what, shared positions, two looks
web/copilot/        copilot settings, voice phrases, local AI, playlists of your own music
web/recap/          session recaps
web/gallery/        screenshots, black box list, and the replay player (replay/),
                    and the montage maker (montage/)
web/stats/          lifetime stats, earnings and ship logbook
web/overlay/        OBS overlay builder (index) and the overlays themselves (view.html)
web/about/          what the app does and how it uses data
web/common.js       shared stream / passphrase code
web/fonts/          Rajdhani, Share Tech Mono, Saira Semi Condensed and B612 (SIL Open Font License, licences included)
proto/              telemetry .proto files from the Star Citizen SDK 5.0.4, unchanged,
                    with their licence (LicenseRef-StarCitizen-Developer-Terms.txt)
relay/              the squad relay (Cloudflare Worker), which can't read what it passes on
.github/workflows/  Windows build on GitHub Actions
```

The SDK crates come from https://github.com/cig-oss/starcitizen-sdk (tag `sc-5.0.4`). The
proto files and SDK crates are covered by the Star Citizen Developer Terms and Licence in
`proto/`: free, non-commercial Star Citizen use only. When a game patch ships a new SDK, update
the tag in `Cargo.toml` and replace `proto/sc/...` with the new files.

## Licences

* **Star Citizen SDK parts** (`proto/` and the SDK crates that Cargo downloads): RSI's
  [Star Citizen Developer Terms and Licence](proto/LicenseRef-StarCitizen-Developer-Terms.txt). Keep that file
  with every copy, and mark your own version as unofficial.
* **Parts by others**, such as fonts, three.js, the head scan and the changed copy of songbird in
  `crates/songbird` (ISC): see [packaging/THIRD-PARTY.txt](packaging/THIRD-PARTY.txt) and the licence files beside them.
* **VerseLink's own code:** no licence has been chosen yet. You can read it here, but ask TCF before you reuse it.

This repository holds no game artwork, RSI logos or StarDeck icons.
