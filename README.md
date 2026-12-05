# Pocket Chess

Небольшое нативное приложение для онлайн-шахмат с друзьями: партии по переписке без часов
(ходите когда удобно — партия ждёт днями) или с контролем времени, которое ведёт сервер.
Клиент — Rust + egui (без Electron/WebView/JS) для Linux, Windows, macOS и Android,
сервер — Rust + Axum + SQLite. Все клиенты играют друг с другом на одном сервере.

![Партия, светлая тема](docs/screenshots/game_full_1280x800_light.png)

| Компактный режим | Мини-режим | Главная |
|---|---|---|
| ![](docs/screenshots/game_compact_360x440_dark.png) | ![](docs/screenshots/game_mini_280x340_light.png) | ![](docs/screenshots/home_480x600_light.png) |

| Android: партия | Android: комнаты | Android: настройки |
|---|---|---|
| ![](docs/screenshots/android_game_dark.png) | ![](docs/screenshots/android_rooms_dark.png) | ![](docs/screenshots/android_settings_ru_light.png) |

## Возможности

- **Без регистрации.** Имя + ключ профиля, хранящийся локально. Ключ можно перенести на другое устройство
  или перевыпустить.
- **Комнаты.** Публичные (видны в лобби) и приватные (вход по коду `XXXX-XXXX`), выбор цвета,
  копирование приглашения, закрытие пустой комнаты, реванш со сменой цветов.
- **Друзья.** Добавление по коду друга или из недавних соперников, статус «в сети», приглашения в партию.
- **Полные правила шахмат** (cozy-chess + собственная логика ничьих): мат, пат, мёртвая позиция,
  троекратное (по требованию) и пятикратное (автоматически) повторение, правила 50 (по требованию)
  и 75 ходов, ничья по соглашению, сдача.
- **Контроль времени:** без часов, 3+0, 3+2, 5+0, 5+3, 10+0, 10+5, 15+10 или свой (от 30 с до 180 мин,
  добавка до 180 с). Часы ведёт сервер; флаг при недостатке материала у соперника — ничья.
- **Сервер авторитетен.** Ходы проверяются на сервере, идемпотентны (`ply` + `cmd_id`), запись в SQLite
  выполняется в транзакции до рассылки. Обрыв связи — не поражение; клиент переподключается сам.
- **Интерфейс:** русский/английский, светлая/тёмная/системная тема, 4 схемы доски, SVG-фигуры
  (cburnett, BSD), перетаскивание и ходы кликами, подсветка последнего хода/шаха/возможных ходов,
  анимация, переворот доски, координаты, история ходов с перемоткой, звуки с громкостью.
- **Три режима окна:** полный (боковое меню), компактный (доска + минимум управления),
  мини (только доска, панель — при наведении). Работают от 280×340 до 1920×1080 и на HiDPI.
- **Окно:** поверх всех окон, трей (свернуть/закрыть в трей), запоминание размера и позиции
  для каждого режима, настраиваемые горячие клавиши.
- **Уведомления** системные, только когда окно не в фокусе; режим «не беспокоить». Фокус не крадётся.
- **История** завершённых партий, просмотр, экспорт PGN (в буфер или файл в «Загрузки») и FEN.
- **Android** (APK, Android 7+): тот же интерфейс во весь экран, касания и экранная клавиатура,
  кнопка вставки из буфера, тот же профиль по ключу. Подробности и отличия — [docs/ANDROID.md](docs/ANDROID.md).

## Запуск из исходников

Нужен Rust 1.95+ (`rustup`), на Linux — заголовки ALSA/xkbcommon/wayland/dbus:

```sh
sudo apt install libasound2-dev libxkbcommon-dev libwayland-dev libdbus-1-dev   # Debian/Ubuntu
cargo run --release -p pocket-chess-server        # сервер на 0.0.0.0:7878
cargo run --release -p pocket-chess               # клиент
```

При первом запуске клиента укажите имя и адрес сервера: `localhost:7878`, `192.168.1.10:7878`
(игра в локальной сети) или `chess.example.org` (через HTTPS/WSS). Схема подставляется сама:
`ws://` для localhost, частных IP-адресов и имён `*.local`/`*.lan`, иначе `wss://`;
можно указать её явно (`ws://host:port`).

Сборка клиента без звука (не нужен ALSA): `cargo build --release -p pocket-chess --no-default-features`.

Горячие клавиши по умолчанию (меняются в настройках; на macOS вместо Ctrl — ⌘):

| Действие | Клавиши |
|---|---|
| Следующий режим окна | Ctrl+M |
| Полный / компактный / мини | Ctrl+1 / Ctrl+2 / Ctrl+3 |
| Поверх всех окон | Ctrl+T |
| Перевернуть доску | Ctrl+F |
| Ход назад / вперёд / к началу / к концу | ← / → / ↑ / ↓ |
| Назад | Esc |

Настройки и ключ профиля лежат в `~/.config/pocketchess/settings.json` (Linux),
`%APPDATA%\PocketChess\PocketChess\config\settings.json` (Windows),
`~/Library/Application Support/org.PocketChess.PocketChess/settings.json` (macOS).
Переменная `POCKET_CHESS_CONFIG_DIR` задаёт другой каталог (удобно для второго профиля на одной машине).

## Развёртывание сервера

Кратко (подробно — [docs/DEPLOY.md](docs/DEPLOY.md)):

```sh
cd deploy
cp .env.example .env        # POCKET_DOMAIN=chess.example.org, ACME_EMAIL=...
docker compose up -d --build   # сервер + Caddy с автоматическим HTTPS
```

Для локальной сети без TLS: `docker compose -f docker-compose.local.yml up -d --build`
или просто запустить бинарник `pocket-chess-server`.

## Тесты

```sh
cargo test --workspace                                                 # правила, протокол, сервер, клиент, e2e
cargo test -p pocket-chess --test screenshots -- --ignored --test-threads=1   # скриншоты (нужен GPU/Vulkan)
```

- `crates/chess-core` — правила (мат, пат, повторения, 50/75 ходов, мёртвые позиции, взятие на проходе,
  превращение, рокировка, PGN/FEN).
- `crates/server/tests/integration.rs` — сервер на временной БД + клиенты по WebSocket: полная партия,
  приватные комнаты, идемпотентность и гонки ходов, ничьи, сдача и реванш, перезапуск сервера,
  часы и флаг, друзья/присутствие/приглашения, лимиты запросов, health.
- `crates/client/tests/e2e.rs` — настоящий сервер и **два клиента**, управляемые через интерфейс:
  создание приватной комнаты, ввод кода, ходы кликами и перетаскиванием, нелегальный ход,
  перезапуск сервера посреди партии с автоматическим переподключением, мат.

## Сборки

GitHub Actions (`.github/workflows/release.yml`, по тегу `v*` или вручную) собирает: Linux AppImage
и .deb, Windows zip с exe, macOS universal .dmg (без подписи), подписанный Android APK (arm64 + x86_64;
нужны секреты с ключом подписи, см. docs/ANDROID.md). CI (`ci.yml`) — тесты на трёх ОС, clippy
и сборка APK.

## Документация

- [docs/PRODUCT_REQUIREMENTS.md](docs/PRODUCT_REQUIREMENTS.md) — требования и их статус
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — устройство клиента, сервера и протокола
- [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) — цвета, типографика, отступы, компоненты
- [docs/DEPLOY.md](docs/DEPLOY.md) — сервер: Docker, HTTPS, бэкапы, обновление
- [docs/ANDROID.md](docs/ANDROID.md) — Android: установка, отличия, сборка, ключ подписи
- [docs/PROGRESS.md](docs/PROGRESS.md) — что сделано и как проверено, замеры производительности
- [ROADMAP.md](ROADMAP.md) — планы

## Лицензии

Код — MIT OR Apache-2.0. Фигуры — cburnett (Wikimedia Commons, BSD), см. `assets/pieces/cburnett/LICENSE.md`.
Шрифт Inter — SIL OFL 1.1. Иконки — Phosphor (MIT).
