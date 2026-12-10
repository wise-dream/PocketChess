# Pocket Chess

A small native app for playing chess with friends. Play correspondence games with no clock
(the game waits for days), or timed games where the server keeps the clock. The client is
Rust and egui, with no Electron, WebView or JavaScript, and runs on Linux, Windows, macOS and
Android. The server is Rust, Axum and SQLite. You don't sign up: you get a profile key, and you
create rooms and invite friends by code.

![A game in the full window, light theme](docs/screenshots/game_full_1280x800_light.png)

| Compact window | Mini window | Android |
|---|---|---|
| ![Compact mode, 360×440, dark theme](docs/screenshots/game_compact_360x440_dark.png) | ![Mini mode, 280×340, board only](docs/screenshots/game_mini_280x340_light.png) | ![Android game screen, dark theme](docs/screenshots/android_game_dark.png) |

**Status:** v0.3.0 (2026-12-10). [Downloads](https://github.com/wise-dream/PocketChess/releases/latest):

| Platform | Build |
|---|---|
| Linux | AppImage, `.deb` |
| Windows | zip with the exe |
| Android 7+ | signed APK |
| macOS | universal `.dmg`, unsigned; the latest with a dmg is [v0.2.0](https://github.com/wise-dream/PocketChess/releases/tag/v0.2.0) |

The server ships as a Linux tarball and as a Docker setup.

## Features

- **Full chess rules.** Checkmate, stalemate, dead positions, threefold and fivefold repetition,
  the 50- and 75-move rules, draw offers and resignation.
- **Time control, kept by the server.** No clock, the usual presets (3+0 to 15+10), or a custom
  control from 30 s to 180 min with up to 180 s increment.
- **Rooms and friends without accounts.** Public rooms in a lobby or private ones joined by code.
  Add friends by code, see who is online, invite them, and play a rematch with colours swapped.
- **Board and moves.** Drag or click to move, queue premoves, draw arrows and square marks, and
  step through the move history. Finished games export as PGN and FEN.
- **Three window modes,** from a full window down to a 280×340 board-only mini window. They can
  stay on top and go to the tray.
- **Settings.** Russian or English, light, dark or system theme, four board styles, sounds, and
  notifications only when the window is not focused.

## Engineering highlights

- **The server is the referee.** A client sends only `{game_id, ply, uci, cmd_id}`. The server
  checks turn, ply and legality, decides the result, charges the clock and persists the move. Only
  then does it broadcast the new state. The client's optimistic move is display-only and is
  replaced by the server's snapshot.
- **Moves are idempotent.** Every move carries a client-generated `cmd_id`. A retry after a
  dropped connection returns the current state instead of playing the move twice; this is enforced
  in memory and by a `UNIQUE(game_id, cmd_id)` constraint. The `ply` number makes a move for an
  outdated position fail instead of landing on the wrong board.
- **Sync by versioned snapshots.** Each change produces a full game snapshot with a version number
  that only grows, and clients ignore anything older than what they have. Duplicated or reordered
  messages are therefore harmless, and a reconnecting client simply receives the current
  snapshot.
- **Commit before broadcast.** SQLite runs in WAL mode with `synchronous=FULL`. Every change is
  one transaction, and in-memory state and broadcasts change only after the commit. A server
  restart loses nothing that a player has seen.
- **Reconnection.** The client uses exponential backoff with jitter (1 s to 30 s), keepalive pings
  and dead-link detection. It re-sends the pending move with the same `cmd_id`.
- **Tests at three levels.** The rules engine has unit tests. Server integration tests run a real
  server on a temporary database with real WebSocket clients. They cover a full game,
  concurrent-move races, idempotent retries, restarts, clocks and rate limits. End-to-end tests
  drive **two real client UIs** against a real server and restart the server in the middle of a
  game.

There is a [write-up of the synchronisation design](https://github.com/wise-dream/wise-dream/blob/main/notes/pocketchess-state-sync.md).

## Architecture

```mermaid
flowchart LR
    ui["egui client<br/>UI thread"] -- "commands" --> net["network thread<br/>reconnect, backoff, keepalive"]
    net == "WebSocket, JSON<br/>PROTOCOL_VERSION=1" ==> ws["server session<br/>auth, rate limits"]
    ws --> core["game core<br/>rules, rooms, clocks"]
    core -- "1. commit" --> db[("SQLite<br/>WAL, synchronous=FULL")]
    core -- "2. broadcast snapshot" --> ws
    net -- "versioned snapshots" --> ui
```

The workspace has five crates:

- `chess-core`: rules on top of `cozy-chess`, plus draw logic, SAN, FEN and PGN.
- `protocol`: the shared message types and the protocol version.
- `server`: Axum and SQLite.
- `client`: the egui app for desktop.
- `android`: a NativeActivity wrapper around the same client.

More detail is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (Russian).

## Run from source

Needs Rust 1.95+. On Linux it also needs the ALSA, xkbcommon, Wayland and D-Bus headers.

```sh
sudo apt install libasound2-dev libxkbcommon-dev libwayland-dev libdbus-1-dev   # Debian/Ubuntu
cargo run --release -p pocket-chess-server        # server on 0.0.0.0:7878
cargo run --release -p pocket-chess               # client
```

To host the server with automatic HTTPS, use the Docker setup in `deploy/` (Caddy). There is
also a variant behind an existing nginx; see [docs/DEPLOY.md](docs/DEPLOY.md) (Russian).

## Tests

```sh
cargo test --workspace                     # rules, protocol, server integration, client e2e
```

On 2026-12-10 at `856c106` this ran 53 tests: 53 passed, 0 failed. Four screenshot tests that
need a GPU are ignored by default. [CI](.github/workflows/ci.yml) runs the tests on Linux,
Windows and macOS, runs `rustfmt` and `clippy`, and builds the Android APK.
[Releases](.github/workflows/release.yml) are built from `v*` tags.

## Measurements

These numbers come from a local test, not from production. Setup:

- **Machine:** a shared 12-thread Xeon E-2276G; server and clients on the same host, over
  loopback; the SQLite database on disk.
- **Build:** release build of `856c106`, measured on 2026-12-10.
- **Load:** 40 moves per game, answered as soon as they arrive; every simulated client has its
  own address.

The harness speaks the project's own protocol crate. The harness, the script and the raw results
are in [`bench/`](bench/):
`bench/run.sh n10 --games 10 --plies 40 --reconnect 10 --seed 1`.

| | 10 games, 20 connections | 100 games, 200 connections |
|---|---|---|
| Moves accepted | 400 of 400 | 4,000 of 4,000 |
| Reply to the mover, p50 / p99 | 44.0 / 52.3 ms | 55.9 / 69.2 ms |
| Move seen by the opponent, p50 / p99 | 19.9 / 47.0 ms | 27.8 / 46.5 ms |
| Reconnect until the game list arrives, p50 | 47.2 ms | 76.8 ms |
| Move re-sent after a dropped connection, applied once | 10 of 10 | 50 of 50 |
| Server memory, idle / peak | 5.1 / 9.9 MiB | 5.2 / 40.1 MiB |

The 44 ms is not processing time. It is Nagle's algorithm meeting delayed ACKs: the server does
not set `TCP_NODELAY`. In a one-line experiment that set it on accepted sockets (not committed),
the 10-game run's median reply dropped to 2.6 ms (p99 4.1 ms), and the opponent's median to
2.6 ms.

Moves within a game are sequential, so moves per second here measure latency, not capacity.
Capacity has not been measured.

## Limitations

- **Idempotency covers moves only.** Retrying "create room" or "create account" after a
  dropped connection can create a duplicate.
- **No event replay.** A reconnecting client is brought up to date with snapshots, not by
  replaying missed events.
- **No lag compensation.** The server charges the clock from when it received the move.
- **One lock.** All commands go through a single lock, held across the SQLite commit. This was a
  deliberate choice: it removes a whole class of races. The cost is that server throughput is
  bounded by commit latency.
- **Nagle's algorithm is on.** The server does not set `TCP_NODELAY`, which adds about 40 ms to
  replies (see [Measurements](#measurements)).
- **The protocol version must match exactly,** so older clients must update.
- **macOS builds are unsigned,** and v0.3.0 has no macOS build because the runner was
  unavailable.

## Documentation

These documents are in Russian:

- [Product requirements and their status](docs/PRODUCT_REQUIREMENTS.md)
- [Architecture: client, server, protocol](docs/ARCHITECTURE.md)
- [Design system](docs/DESIGN_SYSTEM.md)
- [Server deployment, HTTPS, backups](docs/DEPLOY.md)
- [Android](docs/ANDROID.md)
- [Progress log and measurements](docs/PROGRESS.md)
- [Full Russian README](docs/README.ru.md)

## License

The code is available under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at
your option. Other assets have their own licences:

- Chess pieces: cburnett, from Wikimedia Commons, under BSD (see
  `assets/pieces/cburnett/LICENSE.md`).
- The Inter font: SIL OFL 1.1.
- Phosphor icons: MIT.
