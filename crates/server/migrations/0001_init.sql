-- Pocket Chess initial schema. All timestamps are milliseconds since the UNIX epoch.

CREATE TABLE users (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    key_hash     TEXT NOT NULL UNIQUE,          -- SHA-256 (hex) of the secret account key
    friend_code  TEXT NOT NULL UNIQUE,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL
);

-- Rooms waiting for an opponent. A room is deleted once a game starts or it is cancelled.
CREATE TABLE rooms (
    id           TEXT PRIMARY KEY,
    code         TEXT NOT NULL UNIQUE,
    creator_id   TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    visibility   TEXT NOT NULL CHECK (visibility IN ('public', 'private')),
    color_pref   TEXT NOT NULL CHECK (color_pref IN ('white', 'black', 'random')),
    initial_ms   INTEGER,
    increment_ms INTEGER,
    invitee_id   TEXT REFERENCES users(id) ON DELETE CASCADE,
    created_at   INTEGER NOT NULL
);
CREATE INDEX rooms_public ON rooms(visibility, created_at);
CREATE INDEX rooms_creator ON rooms(creator_id);
CREATE INDEX rooms_invitee ON rooms(invitee_id);

CREATE TABLE games (
    id              TEXT PRIMARY KEY,
    white_id        TEXT NOT NULL REFERENCES users(id),
    black_id        TEXT NOT NULL REFERENCES users(id),
    initial_ms      INTEGER,
    increment_ms    INTEGER,
    status          TEXT NOT NULL CHECK (status IN ('active', 'finished')),
    result          TEXT,                       -- '1-0', '0-1', '1/2-1/2'
    reason          TEXT,
    white_ms        INTEGER,                    -- remaining time at turn_started_at
    black_ms        INTEGER,
    turn_started_at INTEGER,                    -- when the running clock started (NULL = not running)
    draw_offer      TEXT,                       -- 'white' / 'black'
    rematch_offer   TEXT,
    rematch_game_id TEXT,
    version         INTEGER NOT NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL,
    ended_at        INTEGER
);
CREATE INDEX games_white ON games(white_id, status, ended_at);
CREATE INDEX games_black ON games(black_id, status, ended_at);
CREATE INDEX games_status ON games(status);

CREATE TABLE moves (
    game_id   TEXT NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    ply       INTEGER NOT NULL,                 -- 0-based half-move index
    uci       TEXT NOT NULL,
    san       TEXT NOT NULL,
    cmd_id    TEXT NOT NULL,                    -- client command id, for idempotency
    played_at INTEGER NOT NULL,
    PRIMARY KEY (game_id, ply),
    UNIQUE (game_id, cmd_id)
);

-- Friendship is stored in both directions.
CREATE TABLE friends (
    user_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    friend_id  TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, friend_id)
);

CREATE TABLE friend_requests (
    from_id    TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id      TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (from_id, to_id)
);
CREATE INDEX friend_requests_to ON friend_requests(to_id);
