//! Prove a non-Python client can talk to the terminal: find its pipe, shake
//! hands, and read one tick.

#[cfg(not(windows))]
fn main() {
    eprintln!("mt5-probe needs Windows, where the terminal's pipe exists.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    use mt5_pipe::client::Client;
    use mt5_pipe::pipe::find_terminal_pipes;
    use std::time::Duration;

    let pipes = match find_terminal_pipes() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("could not list pipes: {e}");
            std::process::exit(1);
        }
    };
    println!("terminal pipes found: {}", pipes.len());
    for p in &pipes {
        println!("  {p}");
    }

    let mut client = match Client::connect_auto(Duration::from_secs(5)) {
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
        Err(e) => eprintln!("tick failed: {e}"),
    }
}
