//! Local load and latency harness for the PocketChess server (added 2026-12-10).
//!
//! Plays N concurrent games of scripted legal moves (2 WebSocket clients per game) against a
//! LOCAL server built from the repository, speaking the project's own `protocol` crate.
//! Measures move round-trip (mover: Req -> Resp), move propagation (mover send -> opponent's
//! Event::Game), reconnect time (connect + Hello -> Welcome, and -> first ActiveGames event),
//! idempotent re-send after a dropped connection, and server RSS / CPU from /proc/<pid>.
//!
//! Usage:
//!   pocketchess-loadtest --url ws://127.0.0.1:PORT/ws --pid SERVER_PID \
//!       --games 100 --plies 40 --reconnect 50 --seed 1 [--think-ms 0] [--xff]
//! `--xff` gives every client its own X-Forwarded-For address; the server must run with
//! POCKET_TRUST_PROXY=1 (otherwise all clients share 127.0.0.1 and hit the per-IP limits:
//! 32 connections, 20 new accounts per hour).

use anyhow::{Context, Result, anyhow, bail};
use chess_core::Game;
use futures_util::{SinkExt, StreamExt};
use protocol::*;
use rand::seq::SliceRandom;
use rand::{SeedableRng, rngs::StdRng};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::sync::{Barrier, mpsc};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;
const RECV_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone)]
struct Args {
    url: String,
    pid: Option<u32>,
    games: usize,
    plies: usize,
    reconnect: usize,
    seed: u64,
    think_ms: u64,
    xff: bool,
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        url: String::new(),
        pid: None,
        games: 10,
        plies: 40,
        reconnect: 0,
        seed: 1,
        think_ms: 0,
        xff: false,
    };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        let val = || v.get(i + 1).cloned().ok_or_else(|| anyhow!("missing value for {}", v[i]));
        match v[i].as_str() {
            "--url" => a.url = val()?,
            "--pid" => a.pid = Some(val()?.parse()?),
            "--games" => a.games = val()?.parse()?,
            "--plies" => a.plies = val()?.parse()?,
            "--reconnect" => a.reconnect = val()?.parse()?,
            "--seed" => a.seed = val()?.parse()?,
            "--think-ms" => a.think_ms = val()?.parse()?,
            "--xff" => {
                a.xff = true;
                i += 1;
                continue;
            }
            o => bail!("unknown arg {o}"),
        }
        i += 2;
    }
    if a.url.is_empty() {
        bail!("--url is required");
    }
    if a.url.contains("wise-dream") || a.url.starts_with("wss://") {
        bail!("refusing to run against a non-local server");
    }
    Ok(a)
}

/// Random legal game of `len` plies in which no move ends the game.
fn scripted_game(seed: u64, len: usize) -> Vec<String> {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut g = Game::new();
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let mut cands = g.legal_moves();
        cands.shuffle(&mut rng);
        let mut chosen = None;
        for m in cands {
            let mut t = g.clone();
            let uci = m.to_string();
            if t.play_uci(&uci).is_ok() && t.outcome().is_none() {
                chosen = Some((t, uci));
                break;
            }
        }
        match chosen {
            Some((t, uci)) => {
                g = t;
                out.push(uci);
            }
            None => break, // extremely unlikely; caller checks the length
        }
    }
    out
}

type Inbox = mpsc::UnboundedReceiver<(Instant, Result<ServerMsg, String>)>;

/// One connected player. A reader task timestamps every server message on arrival, so
/// latencies are measured at arrival even if the game loop handles the message later.
struct Client {
    sink: futures_util::stream::SplitSink<Ws, Message>,
    rx: Inbox,
    reader: tokio::task::JoinHandle<()>,
    next_id: u64,
    key: String,
    ip: String,
    name: String,
    /// Move requests in flight: id -> (sent at, expected ply count)
    outstanding: HashMap<u64, (Instant, usize)>,
    rtts: Vec<f64>,
    errors: Vec<String>,
}

async fn connect_raw(url: &str, key: Option<String>, name: &str, ip: &str, xff: bool) -> Result<(Ws, ServerMsg)> {
    let mut req = url.into_client_request()?;
    if xff {
        req.headers_mut().insert("x-forwarded-for", ip.parse()?);
    }
    let (mut ws, _) = tokio::time::timeout(RECV_TIMEOUT, tokio_tungstenite::connect_async(req))
        .await
        .context("connect timeout")??;
    let hello = ClientMsg::Hello {
        protocol: PROTOCOL_VERSION,
        key,
        name: Some(name.into()),
        client_version: "loadtest".into(),
    };
    ws.send(Message::text(serde_json::to_string(&hello)?)).await?;
    loop {
        match tokio::time::timeout(RECV_TIMEOUT, ws.next()).await.context("hello timeout")? {
            Some(Ok(Message::Text(t))) => return Ok((ws, serde_json::from_str(&t)?)),
            Some(Ok(_)) => continue,
            Some(Err(e)) => return Err(e.into()),
            None => bail!("closed during hello"),
        }
    }
}

impl Client {
    fn from_ws(ws: Ws, key: String, ip: String, name: String) -> Client {
        let (sink, mut stream) = ws.split();
        let (tx, rx) = mpsc::unbounded_channel();
        let reader = tokio::spawn(async move {
            while let Some(m) = stream.next().await {
                let at = Instant::now();
                let item = match m {
                    Ok(Message::Text(t)) => serde_json::from_str::<ServerMsg>(&t).map_err(|e| e.to_string()),
                    Ok(Message::Close(_)) => Err("closed".into()),
                    Ok(_) => continue,
                    Err(e) => Err(e.to_string()),
                };
                let stop = item.is_err();
                if tx.send((at, item)).is_err() || stop {
                    break;
                }
            }
        });
        Client { sink, rx, reader, next_id: 1, key, ip, name, outstanding: HashMap::new(), rtts: vec![], errors: vec![] }
    }

    async fn new(url: &str, name: &str, ip: String, xff: bool) -> Result<Client> {
        let (ws, msg) = connect_raw(url, None, name, &ip, xff).await?;
        let ServerMsg::Welcome { new_key: Some(key), .. } = msg else {
            bail!("expected welcome with key, got {msg:?}");
        };
        Ok(Client::from_ws(ws, key, ip, name.into()))
    }

    async fn login(url: &str, key: &str, name: &str, ip: &str, xff: bool) -> Result<(Client, f64)> {
        let t = Instant::now();
        let (ws, msg) = connect_raw(url, Some(key.into()), name, ip, xff).await?;
        let welcome = ms(t.elapsed());
        if !matches!(msg, ServerMsg::Welcome { new_key: None, .. }) {
            bail!("login: {msg:?}");
        }
        Ok((Client::from_ws(ws, key.into(), ip.into(), name.into()), welcome))
    }

    /// Drops the connection abruptly (no close frame).
    fn kill(self) {
        self.reader.abort();
        drop(self.sink);
    }

    async fn next(&mut self) -> Result<(Instant, ServerMsg)> {
        let (at, m) = tokio::time::timeout(RECV_TIMEOUT, self.rx.recv())
            .await
            .context("recv timeout")?
            .ok_or_else(|| anyhow!("reader ended"))?;
        let m = m.map_err(|e| anyhow!(e))?;
        self.account(at, &m);
        Ok((at, m))
    }

    /// Records the RTT of move responses as they pass by.
    fn account(&mut self, at: Instant, m: &ServerMsg) {
        if let ServerMsg::Resp { id, result } = m
            && let Some((sent, want)) = self.outstanding.remove(id)
        {
            match result {
                Response::Ok { data: Some(Reply::Game { game }) } if game.moves.len() == want => {
                    self.rtts.push(ms(at.duration_since(sent)))
                }
                other => self.errors.push(format!("move rejected: {other:?}")),
            }
        }
    }

    /// Handles everything already received without waiting.
    fn drain(&mut self) {
        while let Ok((at, m)) = self.rx.try_recv() {
            if let Ok(m) = m {
                self.account(at, &m);
            }
        }
    }

    async fn send_req(&mut self, cmd: Command) -> Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let msg = ClientMsg::Req { id, cmd };
        self.sink.send(Message::text(serde_json::to_string(&msg)?)).await?;
        Ok(id)
    }

    async fn send_move(&mut self, game_id: &str, ply: usize, uci: &str) -> Result<Instant> {
        let cmd = Command::Move {
            game_id: game_id.into(),
            ply: ply as u32,
            uci: uci.into(),
            cmd_id: uuid::Uuid::new_v4().simple().to_string(),
        };
        let sent = Instant::now();
        let id = self.send_req(cmd).await?;
        self.outstanding.insert(id, (sent, ply + 1));
        Ok(sent)
    }

    async fn wait_resp(&mut self, id: u64) -> Result<Response> {
        loop {
            if let (_, ServerMsg::Resp { id: rid, result }) = self.next().await?
                && rid == id
            {
                return Ok(result);
            }
        }
    }

    async fn ok(&mut self, cmd: Command) -> Result<Option<Reply>> {
        let id = self.send_req(cmd).await?;
        match self.wait_resp(id).await? {
            Response::Ok { data } => Ok(data),
            Response::Err { code, message } => bail!("{code:?}: {message}"),
        }
    }

    /// Waits until a snapshot of `gid` with at least `len` moves arrives; returns its arrival time.
    async fn wait_game_len(&mut self, gid: &str, len: usize) -> Result<Instant> {
        loop {
            if let (at, ServerMsg::Event { event: Event::Game { game } }) = self.next().await?
                && game.id == gid
                && game.moves.len() >= len
            {
                return Ok(at);
            }
        }
    }

    async fn finish_outstanding(&mut self) -> Result<()> {
        while !self.outstanding.is_empty() {
            self.next().await?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Stats {
    setup_ms: Vec<f64>,
    rtt_ms: Vec<f64>,
    prop_ms: Vec<f64>,
    reconnect_welcome_ms: Vec<f64>,
    reconnect_sync_ms: Vec<f64>,
    idem_ok: usize,
    idem_fail: Vec<String>,
    second_cmd_codes: Vec<String>,
    errors: Vec<String>,
    moves_ok: usize,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn ip_for(n: usize) -> String {
    format!("10.{}.{}.{}", (n >> 16) & 255, (n >> 8) & 255, n & 255)
}

struct Phases {
    setup: Barrier,
    moves: Barrier,
    go_reconnect: Barrier,
    done: Barrier,
}

async fn run_game(i: usize, args: Args, moves: Arc<Vec<String>>, stats: Arc<Mutex<Stats>>, ph: Arc<Phases>) {
    let r = game_inner(i, &args, &moves, &stats, &ph).await;
    if let Err(e) = r {
        stats.lock().unwrap().errors.push(format!("game {i}: {e:#}"));
    }
}

/// Barrier participation must happen exactly once per phase even on error, so phases are
/// tracked and the remaining ones are passed through at the end.
async fn game_inner(i: usize, args: &Args, moves: &[String], stats: &Mutex<Stats>, ph: &Phases) -> Result<()> {
    let mut passed = 0;
    let res = game_body(i, args, moves, stats, ph, &mut passed).await;
    let barriers = [&ph.setup, &ph.moves, &ph.go_reconnect, &ph.done];
    for b in barriers.iter().skip(passed) {
        b.wait().await;
    }
    res
}

async fn game_body(
    i: usize,
    args: &Args,
    moves: &[String],
    stats: &Mutex<Stats>,
    ph: &Phases,
    passed: &mut usize,
) -> Result<()> {
    let t0 = Instant::now();
    let mut a = Client::new(&args.url, &format!("A{i}"), ip_for(2 * i + 1), args.xff).await?;
    let mut b = Client::new(&args.url, &format!("B{i}"), ip_for(2 * i + 2), args.xff).await?;
    let room = match a
        .ok(Command::CreateRoom {
            settings: RoomSettings { visibility: Visibility::Private, color: ColorPref::White, time: None },
        })
        .await?
    {
        Some(Reply::Room { room }) => room,
        r => bail!("create room: {r:?}"),
    };
    let gid = match b.ok(Command::JoinByCode { code: room.code.clone().unwrap() }).await? {
        Some(Reply::Game { game }) => game.id,
        r => bail!("join: {r:?}"),
    };
    stats.lock().unwrap().setup_ms.push(ms(t0.elapsed()));
    ph.setup.wait().await;
    *passed = 1;

    // --- move phase: like the real client, a player answers as soon as it sees the opponent's
    // move in an Event::Game snapshot; the mover's own Resp is timed on arrival by its reader.
    let plies = args.plies;
    let mut props = Vec::with_capacity(plies);
    for ply in 0..plies {
        if args.think_ms > 0 {
            tokio::time::sleep(Duration::from_millis(args.think_ms)).await;
        }
        let (mover, other) = if ply % 2 == 0 { (&mut a, &mut b) } else { (&mut b, &mut a) };
        let sent = mover.send_move(&gid, ply, &moves[ply]).await?;
        let seen = other.wait_game_len(&gid, ply + 1).await?;
        props.push(ms(seen.duration_since(sent)));
        mover.drain();
    }
    a.finish_outstanding().await?;
    b.finish_outstanding().await?;
    {
        let mut s = stats.lock().unwrap();
        for c in [&mut a, &mut b] {
            s.moves_ok += c.rtts.len();
            s.rtt_ms.append(&mut c.rtts);
            s.errors.append(&mut c.errors);
        }
        s.prop_ms.extend(props);
    }
    ph.moves.wait().await;
    *passed = 2;
    ph.go_reconnect.wait().await;
    *passed = 3;

    if i < args.reconnect {
        // (1) plain reconnect of the side to move: drop the socket, log in again with the key,
        // and time Welcome and the first ActiveGames event (the server's resync snapshot list).
        let mover_is_a = plies % 2 == 0;
        let (m, idle) = if mover_is_a { (a, b) } else { (b, a) };
        let (key, ip, name) = (m.key.clone(), m.ip.clone(), m.name.clone());
        m.kill();
        let t = Instant::now();
        let (mut m, welcome) = Client::login(&args.url, &key, &name, &ip, args.xff).await?;
        loop {
            if let (_, ServerMsg::Event { event: Event::ActiveGames { games } }) = m.next().await? {
                if !games.iter().any(|g| g.id == gid && g.ply as usize == plies) {
                    bail!("reconnect: active game missing or wrong ply");
                }
                break;
            }
        }
        let sync = ms(t.elapsed());
        {
            let mut s = stats.lock().unwrap();
            s.reconnect_welcome_ms.push(welcome);
            s.reconnect_sync_ms.push(sync);
        }

        // (2) idempotent re-send: send a move, drop the connection without reading the reply,
        // reconnect and send the very same command (same ply and cmd_id) again.
        let cmd_id = uuid::Uuid::new_v4().simple().to_string();
        let mv = Command::Move { game_id: gid.clone(), ply: plies as u32, uci: moves[plies].clone(), cmd_id };
        m.send_req(mv.clone()).await?;
        m.kill();
        let (mut m, _) = Client::login(&args.url, &key, &name, &ip, args.xff).await?;
        let check = async {
            let g = match m.ok(mv.clone()).await? {
                Some(Reply::Game { game }) => game,
                r => bail!("resend: {r:?}"),
            };
            if g.moves.len() != plies + 1 {
                bail!("resend: expected {} moves, got {}", plies + 1, g.moves.len());
            }
            let g2 = match m.ok(Command::GetGame { game_id: gid.clone() }).await? {
                Some(Reply::Game { game }) => game,
                r => bail!("get: {r:?}"),
            };
            if g2.moves.len() != plies + 1 {
                bail!("after resend: {} moves", g2.moves.len());
            }
            // A *different* command for the same (already played) ply must be refused.
            let id = m
                .send_req(Command::Move {
                    game_id: gid.clone(),
                    ply: plies as u32,
                    uci: moves[plies].clone(),
                    cmd_id: "other".into(),
                })
                .await?;
            let code = match m.wait_resp(id).await? {
                Response::Ok { .. } => "OK(!)".to_string(),
                Response::Err { code, .. } => format!("{code:?}"),
            };
            Ok(code)
        };
        match check.await {
            Ok(code) => {
                let mut s = stats.lock().unwrap();
                s.idem_ok += 1;
                s.second_cmd_codes.push(code);
            }
            Err(e) => stats.lock().unwrap().idem_fail.push(format!("game {i}: {e:#}")),
        }
        m.kill();
        idle.kill();
    } else {
        a.kill();
        b.kill();
    }
    ph.done.wait().await;
    *passed = 4;
    Ok(())
}

// ---------------------------------------------------------------- /proc sampling

#[derive(Clone, Copy, Debug)]
struct ProcSample {
    rss_kib: u64,
    cpu_ticks: u64,
    at: Instant,
}

fn sample(pid: Option<u32>) -> Option<ProcSample> {
    let pid = pid?;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let rss_kib = status
        .lines()
        .find(|l| l.starts_with("VmRSS:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    // after "pid (comm) ": field 3 is index 0 → utime is field 14 → index 11, stime index 12
    let cpu_ticks = f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?;
    Some(ProcSample { rss_kib, cpu_ticks, at: Instant::now() })
}

const CLK_TCK: f64 = 100.0;

fn cpu_pct(a: Option<ProcSample>, b: Option<ProcSample>) -> Option<f64> {
    let (a, b) = (a?, b?);
    let secs = b.at.duration_since(a.at).as_secs_f64();
    Some((b.cpu_ticks - a.cpu_ticks) as f64 / CLK_TCK / secs * 100.0)
}

fn pct(v: &[f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rank = ((p / 100.0) * s.len() as f64).ceil().max(1.0) as usize;
    s[rank.min(s.len()) - 1]
}

fn dist(name: &str, v: &[f64]) -> serde_json::Value {
    let mean = if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 };
    let r = |x: f64| (x * 100.0).round() / 100.0;
    let j = serde_json::json!({
        "n": v.len(),
        "p50": r(pct(v, 50.0)), "p95": r(pct(v, 95.0)), "p99": r(pct(v, 99.0)),
        "max": r(pct(v, 100.0)), "mean": r(mean),
    });
    eprintln!("{name:>22}: {j}");
    j
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() -> Result<()> {
    let args = parse_args()?;
    eprintln!(
        "games={} plies={} reconnect={} think_ms={} xff={} url={}",
        args.games, args.plies, args.reconnect, args.think_ms, args.xff, args.url
    );
    let scripts: Vec<Arc<Vec<String>>> = (0..args.games)
        .map(|i| {
            let s = scripted_game(args.seed * 1_000_003 + i as u64, args.plies + 1);
            assert_eq!(s.len(), args.plies + 1, "could not script game {i}");
            Arc::new(s)
        })
        .collect();

    let s_idle = sample(args.pid);
    let stats = Arc::new(Mutex::new(Stats::default()));
    let n = args.games + 1;
    let ph = Arc::new(Phases {
        setup: Barrier::new(n),
        moves: Barrier::new(n),
        go_reconnect: Barrier::new(n),
        done: Barrier::new(n),
    });
    let t_start = Instant::now();
    let mut handles = Vec::new();
    for (i, script) in scripts.iter().enumerate() {
        handles.push(tokio::spawn(run_game(i, args.clone(), script.clone(), stats.clone(), ph.clone())));
    }

    ph.setup.wait().await;
    let t_setup = t_start.elapsed();
    let s_setup = sample(args.pid);

    // Peak RSS sampler during the move phase.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let peak = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let sampler = {
        let (stop, peak, pid) = (stop.clone(), peak.clone(), args.pid);
        tokio::spawn(async move {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                if let Some(s) = sample(pid) {
                    peak.fetch_max(s.rss_kib, std::sync::atomic::Ordering::Relaxed);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
    };
    let t_moves0 = Instant::now();
    ph.moves.wait().await;
    let t_moves = t_moves0.elapsed();
    let s_moves = sample(args.pid);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = sampler.await;

    // Idle with all connections open (server pings every 25 s; window of 5 s).
    tokio::time::sleep(Duration::from_secs(2)).await;
    let s_conn_idle0 = sample(args.pid);
    tokio::time::sleep(Duration::from_secs(5)).await;
    let s_conn_idle1 = sample(args.pid);

    ph.go_reconnect.wait().await;
    ph.done.wait().await;
    for h in handles {
        let _ = h.await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    let s_after = sample(args.pid);

    let st = stats.lock().unwrap();
    eprintln!("---- results");
    let moves_total = st.moves_ok;
    let rss = |s: Option<ProcSample>| s.map(|s| s.rss_kib);
    let mut codes = st.second_cmd_codes.clone();
    codes.sort();
    codes.dedup();
    let out = serde_json::json!({
        "games": args.games,
        "plies_per_game": args.plies,
        "connections": 2 * args.games,
        "think_ms": args.think_ms,
        "setup_wall_s": t_setup.as_secs_f64(),
        "move_phase_wall_s": t_moves.as_secs_f64(),
        "moves_ok": moves_total,
        "moves_per_s": moves_total as f64 / t_moves.as_secs_f64(),
        "setup_per_game_ms": dist("setup per game ms", &st.setup_ms),
        "move_rtt_ms": dist("move rtt ms", &st.rtt_ms),
        "move_propagation_ms": dist("move propagation ms", &st.prop_ms),
        "reconnect_welcome_ms": dist("reconnect->welcome ms", &st.reconnect_welcome_ms),
        "reconnect_sync_ms": dist("reconnect->sync ms", &st.reconnect_sync_ms),
        "idempotent_resend_ok": st.idem_ok,
        "idempotent_resend_fail": st.idem_fail,
        "second_cmd_same_ply_codes": codes,
        "errors": st.errors.iter().take(10).collect::<Vec<_>>(),
        "error_count": st.errors.len(),
        "server": {
            "rss_kib_idle_before": rss(s_idle),
            "rss_kib_after_setup": rss(s_setup),
            "rss_kib_peak_moves": peak.load(std::sync::atomic::Ordering::Relaxed),
            "rss_kib_after_moves": rss(s_moves),
            "rss_kib_after_disconnect": rss(s_after),
            "cpu_pct_move_phase": cpu_pct(s_setup, s_moves),
            "cpu_pct_idle_with_conns_5s": cpu_pct(s_conn_idle0, s_conn_idle1),
        }
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
