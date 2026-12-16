//! Stream ticks from the terminal, then check nothing was missed.
//!
//! Streams for a while, then asks the terminal for the same window with
//! copy_ticks_range and compares. A cursor-driven poller should match the
//! terminal's own account of the interval exactly.

#[cfg(windows)]
fn main() {
    use metatrader5::client::Client;
    use metatrader5::pipe::find_terminal_pipes;
    use metatrader5::stream::TickStream;
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    let symbol = std::env::args().nth(1).unwrap_or_else(|| "EURUSD".into());
    let secs: u64 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);

    let name = find_terminal_pipes()
        .expect("list pipes")
        .into_iter()
        .next()
        .expect("no pipe");
    let mut client = Client::connect(&name, Duration::from_secs(5)).expect("connect");
    println!("build {}", client.handshake().expect("handshake"));

    // Prime from the latest tick so we stream forward, not replay the day.
    let start_tick = client.symbol_info_tick(&symbol).expect("priming tick");
    let started = start_tick.time_msc;
    println!("{symbol}: streaming from {started} for {secs}s");

    // Which primitive is cheaper? symbol_info_tick reads a cached value;
    // copy_ticks_from does a history lookup. Measure before choosing.
    {
        let mut one = Vec::new();
        let mut many = Vec::new();
        for _ in 0..2000 {
            let t0 = Instant::now();
            let _ = client.symbol_info_tick(&symbol);
            one.push(t0.elapsed());
            let t1 = Instant::now();
            let _ = client.copy_ticks_from(&symbol, started, 64);
            many.push(t1.elapsed());
        }
        one.sort();
        many.sort();
        let us = |v: &Vec<Duration>| v[v.len() / 2].as_secs_f64() * 1e6;
        println!(
            "COST: symbol_info_tick p50 {:.1}us vs copy_ticks_from p50 {:.1}us ({:.0}x)",
            us(&one),
            us(&many),
            us(&many) / us(&one).max(0.001)
        );
    }

    let mut stream = TickStream::new(client, &symbol, started);
    let mut seen: Vec<(i64, f64, f64)> = Vec::new();
    let mut polls = 0u64;
    let run = Instant::now();
    while run.elapsed() < Duration::from_secs(secs) {
        match stream.poll() {
            Ok(batch) => {
                polls += 1;
                for t in batch {
                    seen.push((t.time_msc, t.bid, t.ask));
                }
            }
            Err(e) => {
                println!("poll failed after {polls} polls: {e}");
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let ended = stream.cursor_msc();

    let ids: HashSet<_> = seen
        .iter()
        .map(|t| (t.0, t.1.to_bits(), t.2.to_bits()))
        .collect();
    println!(
        "STREAM: {} ticks over {polls} polls, {} distinct -> {} duplicate(s)",
        seen.len(),
        ids.len(),
        seen.len() - ids.len()
    );

    // Ground truth: ask the terminal for the same window.
    let mut client = stream.into_client();
    match client.copy_ticks_range(&symbol, started, ended) {
        Ok(truth) => {
            let t_ids: HashSet<_> = truth
                .iter()
                .map(|t| (t.time_msc, t.bid.to_bits(), t.ask.to_bits()))
                .collect();
            let missed: Vec<_> = t_ids.difference(&ids).collect();
            println!(
                "TRUTH : copy_ticks_range({started}..{ended}) = {} ticks, {} distinct",
                truth.len(),
                t_ids.len()
            );
            println!(
                "VERDICT: missed {} of the terminal's own ticks{}",
                missed.len(),
                if missed.is_empty() {
                    " - exhaustive"
                } else {
                    ""
                }
            );
        }
        Err(e) => println!("TRUTH : unavailable ({e})"),
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the terminal's pipe exists only on Windows");
    std::process::exit(2);
}
