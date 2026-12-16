//! Can the pipe replace an EA for tick delivery?
//!
//! Three questions: does the terminal push anything unasked, how fast is a
//! poll round trip, and does a time cursor over copy_ticks_from recover the
//! ticks that fall between polls.

#[cfg(windows)]
fn main() {
    use metatrader5::client::{cmd, Client};
    use metatrader5::codec::{encode_request, read_response, Arg};
    use metatrader5::pipe::PipeTransport;
    use std::io::Write;
    use std::time::{Duration, Instant};

    let symbol = std::env::args().nth(1).unwrap_or_else(|| "EURUSD".into());
    // Discover rather than take a name: a pipe name threaded through several
    // shells arrives with its backslashes mangled.
    let name = metatrader5::pipe::find_terminal_pipes()
        .expect("list pipes")
        .into_iter()
        .next()
        .expect("no terminal pipe");
    println!("pipe {name}");

    // 1. Push: handshake, then listen without asking for anything.
    let mut t = PipeTransport::connect(&name, Duration::from_secs(3)).expect("connect");
    t.write_all(&encode_request(
        cmd::HANDSHAKE,
        &[Arg::U32(3), Arg::Str("Python")],
    ))
    .expect("handshake write");
    let _ = read_response(&mut t).expect("handshake reply");
    let listen = Instant::now();
    match read_response(&mut t) {
        Ok(r) => println!(
            "PUSH: unsolicited frame, cmd {} after {:?}",
            r.cmd,
            listen.elapsed()
        ),
        Err(e) => println!("PUSH: none in {:?} ({e})", listen.elapsed()),
    }
    drop(t);

    // 2. Poll latency.
    let mut c = Client::connect(&name, Duration::from_secs(3)).expect("client");
    println!("build {}", c.handshake().expect("handshake"));
    let mut lat = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let run = Instant::now();
    while run.elapsed() < Duration::from_secs(10) {
        let t0 = Instant::now();
        match c.symbol_info_tick(&symbol) {
            Ok(tk) => {
                lat.push(t0.elapsed());
                seen.insert(tk.time_msc);
            }
            Err(e) => {
                println!("poll failed after {} polls: {e}", lat.len());
                break;
            }
        }
    }
    lat.sort();
    let us = |d: &Duration| d.as_secs_f64() * 1e6;
    println!(
        "POLL: {} polls in 10s, p50 {:.0}us p95 {:.0}us max {:.0}us, {} distinct ticks",
        lat.len(),
        us(&lat[lat.len() / 2]),
        us(&lat[lat.len() * 95 / 100]),
        us(lat.last().unwrap()),
        seen.len()
    );

    // 3. Does a time cursor recover everything? Ask for ticks since the
    //    oldest one polling saw, and compare counts.
    let first = *seen.iter().next().unwrap();
    match c.copy_ticks_from(&symbol, first, 1_000) {
        Ok(v) => println!(
            "CURSOR: copy_ticks_from(since poll's first tick) returned {} ticks vs {} polled",
            v.len(),
            seen.len()
        ),
        Err(e) => println!("CURSOR: failed ({e})"),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the terminal's pipe exists only on Windows");
    std::process::exit(2);
}
