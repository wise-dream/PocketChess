# Развёртывание сервера Pocket Chess

Сервер — один бинарник `pocket-chess-server` (≈7 МБ) с SQLite-базой в одном файле.
Он слушает HTTP: `/ws` — WebSocket для клиентов, `/health` — проверка живости, `/` — короткая справка.
TLS сервер не делает сам: для работы через интернет ставьте перед ним Caddy или nginx.

## Переменные окружения

| Переменная | По умолчанию | Назначение |
|---|---|---|
| `POCKET_BIND` | `0.0.0.0:7878` | адрес и порт |
| `POCKET_DB` | `pocket-chess.db` | путь к файлу базы (создаётся сам) |
| `POCKET_TRUST_PROXY` | `false` | брать IP клиента из `X-Forwarded-For` — включайте **только** за своим прокси |
| `RUST_LOG` | `info` | уровень логов (`warn`, `debug`, …) |

Флаги: `--version`, `--help`, `--healthcheck` (код возврата 0, если `/health` на локальном порту отвечает).

## Вариант 1: Docker Compose + Caddy (HTTPS автоматически)

Нужен сервер с Docker, доменное имя с A/AAAA-записью на него и открытые порты 80 и 443.

```sh
git clone https://github.com/wise-dream/PocketChess.git && cd PocketChess/deploy
cp .env.example .env
$EDITOR .env                # POCKET_DOMAIN=chess.example.org, ACME_EMAIL=you@example.org
docker compose up -d --build
docker compose ps           # server должен стать healthy
curl https://chess.example.org/health    # → ok
```

Caddy сам получает и продлевает сертификат Let's Encrypt. В клиенте указывается просто
`chess.example.org` — будет использовано `wss://chess.example.org/ws`.

Данные лежат в томе `pocket-data` (база), сертификаты — в `caddy-data`.

## Вариант 2: локальная сеть, без TLS

```sh
cd deploy && docker compose -f docker-compose.local.yml up -d --build
```

или без Docker: `./pocket-chess-server` (по умолчанию слушает все интерфейсы на 7878).
В клиентах указывается `192.168.x.y:7878`. Не выставляйте такой сервер в интернет без TLS:
ключ профиля передаётся при подключении.

## Вариант 3: nginx уже стоит на сервере

Caddy не нужен (nginx и так занимает порты 80/443). Сервер слушает только `127.0.0.1:7878`,
снаружи к нему ходят через nginx.

```sh
git clone https://github.com/wise-dream/PocketChess.git && cd PocketChess/deploy
sudo docker compose -f docker-compose.nginx.yml up -d --build
curl http://127.0.0.1:7878/health                      # → ok

# сайт в nginx (в файле замените домен, если он другой)
sudo cp nginx-chess.conf /etc/nginx/sites-available/chess.wise-dream.site
sudo ln -s /etc/nginx/sites-available/chess.wise-dream.site /etc/nginx/sites-enabled/
sudo nginx -t && sudo systemctl reload nginx

# HTTPS-сертификат Let's Encrypt (certbot сам допишет 443 и редирект)
sudo apt install -y certbot python3-certbot-nginx
sudo certbot --nginx -d chess.wise-dream.site

curl https://chess.wise-dream.site/health              # → ok
```

Важное в конфиге (`deploy/nginx-chess.conf`): заголовки `Upgrade`/`Connection` для WebSocket,
`proxy_read_timeout 1h` для долгих соединений и `X-Forwarded-For $remote_addr` (перезапись, а не
добавление — сервер с `POCKET_TRUST_PROXY=true` берёт IP клиента из этого заголовка для лимитов).
Для бэкапа в этом варианте: `./backup.sh` работает так же, указав compose-файл:
`COMPOSE_FILE=docker-compose.nginx.yml ./backup.sh`.

## Резервное копирование

База работает в режиме WAL, поэтому простое копирование файла на ходу может дать неконсистентную копию.
Используйте онлайн-бэкап SQLite:

```sh
cd deploy && ./backup.sh ./backups      # → backups/pocket-chess-YYYYMMDD-HHMMSS.db
```

Без Docker: `sqlite3 /path/pocket-chess.db ".backup '/backups/pocket-chess-$(date +%F).db'"`.
Для регулярных копий — cron, например `0 4 * * * cd /srv/PocketChess/deploy && ./backup.sh /srv/backups`.

## Восстановление

```sh
cd deploy
docker compose stop server
VOL=$(docker volume ls -q | grep pocket-data)
docker run --rm -v $VOL:/data -v /srv/backups:/b alpine:3 \
  sh -c 'rm -f /data/pocket-chess.db-wal /data/pocket-chess.db-shm && cp /b/pocket-chess-XXXX.db /data/pocket-chess.db && chown 10001 /data/pocket-chess.db'
docker compose start server
```

Клиенты переподключатся сами; партии продолжатся с сохранённой позиции. Часы, которые шли в момент
остановки, при загрузке ставятся на паузу (время простоя сервера ни у кого не списывается).

## Обновление

```sh
./backup.sh ./backups                 # на всякий случай
git pull
docker compose up -d --build          # пересборка и перезапуск
```

Миграции схемы (`crates/server/migrations`) применяются автоматически при старте. Сервер корректно
завершает работу по SIGTERM (`stop_grace_period: 20s`). Протокол версионирован (`PROTOCOL_VERSION`):
несовместимый клиент получает понятную ошибку вместо странного поведения.

## Ограничения и защита

- лимит запросов: 40 подряд, затем 10 в секунду на соединение; при злоупотреблении соединение закрывается;
- не более 32 одновременных соединений с одного IP и 20 новых профилей с одного IP в час;
- кадр WebSocket — не больше 16 КиБ; без `Hello` за 10 с и без активности 75 с соединение закрывается;
- ключи профилей в базе хранятся только в виде SHA-256.

## Мониторинг

`/health` возвращает `ok` (используется Docker healthcheck). Логи — в stdout (`docker compose logs -f server`).
