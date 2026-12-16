//! Prove a non-Python client can talk to the terminal: find its pipe, shake
//! hands, and read one tick.

#[cfg(not(windows))]
fn main() {
    eprintln!("mt5-probe needs Windows, where the terminal's pipe exists.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    use metatrader5::client::Client;
    use metatrader5::pipe::find_terminal_pipes;
    use std::time::Duration;

    // An explicit name is how this works under Wine, where the pipe
    // directory cannot be listed even though the pipe itself is live.
    let explicit = std::env::args().nth(1);

    // Process discovery: the only kind that works inside a Wine prefix.
    match metatrader5::terminals::find_running_terminals() {
        Ok(ts) => {
            println!("process discovery found {} terminal(s)", ts.len());
            for t in &ts {
                println!("  pid {} at {}", t.pid, t.exe_path);
                println!("    -> {}", t.pipe_name);
            }
        }
        Err(e) => println!("process discovery failed: {e}"),
    }

    match find_terminal_pipes() {
        Ok(pipes) => {
            println!("enumeration found {} terminal pipe(s)", pipes.len());
            for p in &pipes {
                println!("  {p}");
            }
        }
        Err(e) => println!("enumeration failed: {e}"),
    }

    let connect = match &explicit {
        Some(name) => {
            println!("connecting to the name given on the command line");
            Client::connect(name, Duration::from_secs(5))
        }
        None => Client::connect_auto(Duration::from_secs(5)),
    };
    let mut client = match connect {
        Ok(c) => c,
        Err(e) => {
            eprintln!("connect failed: {e}");
            std::process::exit(1);
        }
    };

    match client.handshake() {
        Ok(build) => println!("handshake ok, terminal build {build}"),
        Err(e) => {
            eprintln!("handshake failed: {e}");
            std::process::exit(1);
        }
    }

    match client.symbol_info_tick("EURUSD") {
        Ok(t) => println!("EURUSD  bid {}  ask {}  time {}", t.bid, t.ask, t.time),
        Err(e) => {
            eprintln!("tick failed: {e}");
            std::process::exit(1);
        }
    }
}
