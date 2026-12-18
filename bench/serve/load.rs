//! The load for the server benchmark (decision 0064): standard library only, built with
//! `rustc`, so nothing it does is a collector's pause or another runtime's scheduler.
//!
//!   load <port> <bodies> --connections N --seconds S [--warmup W] (--rate R | --closed)
//!
//! `bodies` is a file with one JSON body a line; each request is a `POST /ask` with the
//! next one. Every connection is kept open.
//!
//! With `--rate`, requests are sent on a timetable (an open loop): request `n` is due at
//! `n / R` seconds, whatever became of the ones before, and its time is counted from when
//! it was due, not from when it was sent. A server that stalls for 50 ms is charged for
//! every request that should have gone out meanwhile, which a loop that waits for each
//! answer before sending the next would hide. One thread keeps the timetable and never
//! sleeps: it turns over the connections without waiting on any, because a thread that
//! sleeps until a request is due wakes late by more than the times being measured (about
//! 2 ms on macOS, measured). That costs one core for the length of the run.
//!
//! With `--closed`, each connection has a thread and sends as soon as it has its answer:
//! that measures how many a second the server can do.
//!
//! Prints one line of JSON: counts by status, and the times in milliseconds.

use std::collections::{BTreeMap, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

struct Options {
    port: u16,
    bodies: Vec<Vec<u8>>,
    connections: usize,
    seconds: f64,
    warmup: f64,
    rate: Option<f64>,
}

fn usage() -> ! {
    eprintln!("usage: load <port> <bodies> --connections N --seconds S [--warmup W] (--rate R | --closed)");
    std::process::exit(2);
}

fn options() -> Options {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let port: u16 = args[0].parse().unwrap_or_else(|_| usage());
    let text = std::fs::read_to_string(&args[1]).unwrap_or_else(|e| {
        eprintln!("can't read {}: {e}", args[1]);
        std::process::exit(2);
    });
    // Each request whole, ready to write. `Host` names the port too, as a browser's does: a
    // Cairn server answers only to its own name at its own port (the security audit of
    // Phase 4, 4-2).
    let bodies: Vec<Vec<u8>> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|body| {
            format!(
                "POST /ask HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        })
        .collect();
    if bodies.is_empty() {
        usage();
    }
    let mut o = Options {
        port,
        bodies,
        connections: 16,
        seconds: 10.0,
        warmup: 0.0,
        rate: None,
    };
    let mut closed = false;
    let mut i = 2;
    while i < args.len() {
        let value = |i: usize| -> f64 {
            args.get(i + 1)
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| usage())
        };
        match args[i].as_str() {
            "--connections" => o.connections = value(i) as usize,
            "--seconds" => o.seconds = value(i),
            "--warmup" => o.warmup = value(i),
            "--rate" => o.rate = Some(value(i)),
            "--closed" => {
                closed = true;
                i += 1;
                continue;
            }
            _ => usage(),
        }
        i += 2;
    }
    if closed == o.rate.is_some() || o.connections == 0 {
        usage();
    }
    o
}

/// One connection, and what has been read from it beyond the last response.
struct Line {
    stream: TcpStream,
    buffer: Vec<u8>,
}

fn connect(port: u16) -> std::io::Result<Line> {
    let stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    Ok(Line {
        stream,
        buffer: Vec::with_capacity(4096),
    })
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|at| at + from)
}

/// A response at the start of `buffer`: its status and how many bytes it is, `None` while
/// some of it is still to come.
fn response(buffer: &[u8]) -> std::io::Result<Option<(u16, usize)>> {
    let Some(head) = find(buffer, b"\r\n\r\n", 0) else {
        return Ok(None);
    };
    let bad = || std::io::Error::from(ErrorKind::InvalidData);
    let text = String::from_utf8_lossy(&buffer[..head]).to_ascii_lowercase();
    let status: u16 = text
        .get(9..12)
        .and_then(|s| s.parse().ok())
        .ok_or_else(bad)?;
    let mut length = 0;
    let mut chunked = false;
    for line in text.lines().skip(1) {
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse::<usize>().map_err(|_| bad())?;
        } else if let Some(value) = line.strip_prefix("transfer-encoding:") {
            chunked = value.contains("chunked");
        }
    }
    let mut at = head + 4;
    if !chunked {
        return Ok((buffer.len() >= at + length).then_some((status, at + length)));
    }
    loop {
        let Some(end) = find(buffer, b"\r\n", at) else {
            return Ok(None);
        };
        let digits = std::str::from_utf8(&buffer[at..end]).map_err(|_| bad())?;
        let size = usize::from_str_radix(digits.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| bad())?;
        at = end + 2 + size + 2;
        if buffer.len() < at {
            return Ok(None);
        }
        if size == 0 {
            return Ok(Some((status, at)));
        }
    }
}

impl Line {
    /// Reads what has arrived. `Ok(false)` when nothing has, on a connection that doesn't wait.
    fn more(&mut self) -> std::io::Result<bool> {
        let mut chunk = [0u8; 8192];
        match self.stream.read(&mut chunk) {
            Ok(0) => Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                self.buffer.extend_from_slice(&chunk[..n]);
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The status of the response that has arrived whole, if one has.
    fn arrived(&mut self) -> std::io::Result<Option<u16>> {
        Ok(response(&self.buffer)?.map(|(status, size)| {
            self.buffer.drain(..size);
            status
        }))
    }

    /// Sends one request and waits for its response. Returns the status.
    fn ask(&mut self, request: &[u8]) -> std::io::Result<u16> {
        self.stream.write_all(request)?;
        loop {
            if let Some(status) = self.arrived()? {
                return Ok(status);
            }
            if !self.more()? {
                return Err(ErrorKind::TimedOut.into());
            }
        }
    }
}

#[derive(Default)]
struct Tally {
    /// Microseconds, of the requests after the warm-up that were answered with a 200.
    times: Vec<u32>,
    statuses: BTreeMap<u16, u64>,
    /// Requests that got no answer: the connection failed or closed.
    lost: u64,
    /// Requests of the timetable that were never sent: every connection was still
    /// waiting when the run ended.
    unsent: u64,
    /// The longest the timetable's own thread went without a turn, in microseconds: what
    /// the machine took from the measuring, which no server answers for.
    held_up: u64,
}

impl Tally {
    fn answered(&mut self, status: u16, took: Duration) {
        *self.statuses.entry(status).or_default() += 1;
        if status == 200 {
            self.times
                .push(took.as_micros().min(u128::from(u32::MAX)) as u32);
        }
    }
}

/// `--closed`: one connection, sending as soon as it has its answer.
fn closed(o: &Options, k: usize, start: Instant) -> Tally {
    let mut tally = Tally::default();
    let mut line = connect(o.port).ok();
    let measured = start + Duration::from_secs_f64(o.warmup);
    let end = measured + Duration::from_secs_f64(o.seconds);
    while Instant::now() < start {
        std::hint::spin_loop();
    }
    for n in 0usize.. {
        let sent = Instant::now();
        if sent >= end {
            break;
        }
        let request = &o.bodies[(n * o.connections + k) % o.bodies.len()];
        let answered = match line.as_mut() {
            Some(open) => open.ask(request),
            None => Err(ErrorKind::NotConnected.into()),
        };
        match answered {
            Ok(status) if sent >= measured => tally.answered(status, sent.elapsed()),
            Ok(_) => {}
            Err(_) => {
                if sent >= measured {
                    tally.lost += 1;
                }
                line = connect(o.port).ok();
                if line.is_none() {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
    tally
}

/// `--rate`: the timetable, kept by one thread that waits on nothing.
fn timetable(o: &Options, rate: f64, start: Instant) -> Tally {
    let mut tally = Tally::default();
    let dial = |port| -> Option<Line> {
        let line = connect(port).ok()?;
        line.stream.set_nonblocking(true).ok()?;
        Some(line)
    };
    let mut lines: Vec<Option<Line>> = (0..o.connections).map(|_| dial(o.port)).collect();
    // For each connection, when the request it is waiting on was due.
    let mut waiting: Vec<Option<Instant>> = vec![None; o.connections];
    // The connections with nothing in flight, the one longest unused first: a server closes
    // a connection left idle (Node after five seconds), and a request sent as it does is
    // lost by no fault of the server's.
    let mut free: VecDeque<usize> = (0..o.connections).collect();
    let measured = start + Duration::from_secs_f64(o.warmup);
    let end = measured + Duration::from_secs_f64(o.seconds);
    let due = |n: u64| start + Duration::from_secs_f64(n as f64 / rate);
    let mut n = 0u64;
    let mut last = Instant::now();
    loop {
        let now = Instant::now();
        if now >= measured {
            tally.held_up = tally.held_up.max((now - last).as_micros() as u64);
        }
        last = now;
        // Everything due by now goes out, while there is a connection to carry it. What
        // is due and can't go waits its turn, and its time is still counted from `due`.
        while due(n) <= now && due(n) < end {
            let Some(k) = free.pop_front() else { break };
            let request = &o.bodies[(n as usize) % o.bodies.len()];
            let sent = match lines[k].as_mut() {
                Some(line) => {
                    // A request is far smaller than the socket's buffer, so this doesn't wait.
                    let mut left = &request[..];
                    loop {
                        match line.stream.write(left) {
                            Ok(wrote) if wrote == left.len() => break true,
                            Ok(wrote) => left = &left[wrote..],
                            Err(e) if e.kind() == ErrorKind::WouldBlock => std::hint::spin_loop(),
                            Err(_) => break false,
                        }
                    }
                }
                None => false,
            };
            if sent {
                waiting[k] = Some(due(n));
            } else {
                if due(n) >= measured {
                    tally.lost += 1;
                }
                lines[k] = dial(o.port);
                free.push_back(k);
            }
            n += 1;
        }
        let mut busy = false;
        for k in 0..o.connections {
            let Some(was_due) = waiting[k] else { continue };
            busy = true;
            let line = lines[k]
                .as_mut()
                .expect("a connection that is waiting is open");
            let status = match line.more() {
                Ok(true) => line.arrived(),
                Ok(false) => continue,
                Err(e) => Err(e),
            };
            match status {
                Ok(None) => {}
                Ok(Some(status)) => {
                    if was_due >= measured {
                        tally.answered(status, was_due.elapsed());
                    }
                    waiting[k] = None;
                    free.push_back(k);
                }
                Err(_) => {
                    if was_due >= measured {
                        tally.lost += 1;
                    }
                    lines[k] = dial(o.port);
                    waiting[k] = None;
                    free.push_back(k);
                }
            }
        }
        if due(n) >= end && !busy {
            break;
        }
        // Past the end with answers still owed: they have five seconds, then they are lost.
        if now >= end + Duration::from_secs(5) {
            tally.lost += waiting
                .iter()
                .flatten()
                .filter(|was_due| **was_due >= measured)
                .count() as u64;
            break;
        }
        if now >= end && due(n) < end {
            // Due before the end and never sent: no connection came free in time.
            while due(n) < end {
                if due(n) >= measured {
                    tally.unsent += 1;
                }
                n += 1;
            }
        }
        std::hint::spin_loop();
    }
    tally
}

fn main() {
    let o = options();
    let start = Instant::now() + Duration::from_millis(50);
    let all: Vec<Tally> = match o.rate {
        Some(rate) => vec![timetable(&o, rate, start)],
        None => std::thread::scope(|scope| {
            let handles: Vec<_> = (0..o.connections)
                .map(|k| {
                    let o = &o;
                    scope.spawn(move || closed(o, k, start))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().expect("a connection's thread ended"))
                .collect()
        }),
    };
    let mut times: Vec<u32> = all.iter().flat_map(|t| t.times.iter().copied()).collect();
    times.sort_unstable();
    let mut statuses: BTreeMap<u16, u64> = BTreeMap::new();
    for tally in &all {
        for (status, count) in &tally.statuses {
            *statuses.entry(*status).or_default() += count;
        }
    }
    let lost: u64 = all.iter().map(|t| t.lost).sum();
    let unsent: u64 = all.iter().map(|t| t.unsent).sum();
    let held_up = all.iter().map(|t| t.held_up).max().unwrap_or(0) as f64 / 1000.0;
    // The time under which this share of the answered requests came back.
    let at = |share: f64| -> f64 {
        if times.is_empty() {
            return 0.0;
        }
        let rank = ((times.len() as f64) * share).ceil() as usize;
        f64::from(times[rank.clamp(1, times.len()) - 1]) / 1000.0
    };
    let mean = if times.is_empty() {
        0.0
    } else {
        times.iter().map(|&t| f64::from(t)).sum::<f64>() / times.len() as f64 / 1000.0
    };
    let by_status: Vec<String> = statuses
        .iter()
        .map(|(status, count)| format!("\"{status}\":{count}"))
        .collect();
    println!(
        "{{\"ok\":{},\"statuses\":{{{}}},\"lost\":{lost},\"unsent\":{unsent},\"heldUp\":{held_up:.3},\"seconds\":{},\"perSecond\":{:.1},\"mean\":{mean:.3},\"p50\":{:.3},\"p90\":{:.3},\"p99\":{:.3},\"p999\":{:.3},\"max\":{:.3}}}",
        times.len(),
        by_status.join(","),
        o.seconds,
        times.len() as f64 / o.seconds,
        at(0.50),
        at(0.90),
        at(0.99),
        at(0.999),
        at(1.0),
    );
}
