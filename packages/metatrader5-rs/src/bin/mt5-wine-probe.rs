//! Answer one question: can this crate reach the terminal's pipe from inside a
//! Wine prefix, and how far up the stack does it get?
//!
//! The README claims Wine works and explains why the pipe name must be
//! computed rather than enumerated, but that is reasoning, not a measurement -
//! every test so far ran on a real Windows VM. Three layers are tried in turn,
//! because they can fail independently and the answer differs for each.
//!
//! - **enumeration** - process list; expected to work.
//! - **pipe namespace** - `read_dir` on the pipe directory, which is
//!   `NtQueryDirectoryFile` underneath. A different API from the one above,
//!   and the one Wine answers `STATUS_BAD_DEVICE_TYPE` for.
//! - **raw connect** - the derived name, no identity check. The core question.
//! - **verified** - `connect_to_terminal`, which also calls `OpenProcess`,
//!   `GetTokenInformation` and `EqualSid`. Wine implements those to varying
//!   depth, and a client that cannot verify must refuse to send credentials,
//!   so this decides whether `login` is usable here at all.
//!
//! Read-only throughout: a handshake, terminal_info and one tick. Takes the
//! terminal's exe path as its argument.
#[cfg(not(windows))]
fn main() {
    eprintln!("this probe only means anything on Windows or inside a Wine prefix");
}

#[cfg(windows)]
use metatrader5::prelude::*;

#[cfg(windows)]
fn main() {
    let exe = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: mt5-wine-probe <terminal64.exe path>");
        std::process::exit(2);
    });
    println!("wine probe against {exe}");
    println!(
        "derived pipe: {}",
        metatrader5::naming::pipe_name_for_terminal(&exe)
    );

    print!("1. enumeration ....... ");
    match metatrader5::terminals::find_running_terminals() {
        Ok(t) => println!("works, {} terminal(s)", t.len()),
        Err(e) => println!("unavailable: {e}"),
    }

    // The README's Wine claim is about THIS call, not the one above: process
    // enumeration is CreateToolhelp32Snapshot, namespace listing is read_dir
    // on \\.\pipe\, which is NtQueryDirectoryFile underneath. They can and do
    // behave differently, so the claim needs its own measurement.
    print!("1b. pipe namespace ... ");
    match metatrader5::pipe::find_terminal_pipes() {
        Ok(p) => println!("listable, {} MT5 pipe(s): {:?}", p.len(), p),
        Err(e) => println!("NOT listable: {e} (kind {:?})", e.kind()),
    }

    print!("2. raw connect ....... ");
    let name = metatrader5::naming::pipe_name_for_terminal(&exe);
    match Client::connect(&name, Duration::from_secs(5)) {
        Ok(mut c) => match c.version() {
            Ok(v) => println!("OK, terminal build {v:?}"),
            Err(e) => println!("connected but handshake failed: {e}"),
        },
        Err(e) => println!("FAILED: {e}"),
    }

    print!("3. verified connect .. ");
    match Client::connect_to_terminal(&exe, Duration::from_secs(5)) {
        Ok(mut c) => {
            println!("OK, identity confirmed");
            match c.terminal_info() {
                Ok(i) => println!(
                    "   terminal_info: build {}, connected={}",
                    i.build, i.connected
                ),
                Err(e) => println!("   terminal_info failed: {e}"),
            }
            match c.symbol_info_tick("EURUSD") {
                Ok(t) => println!("   EURUSD tick: bid {} ask {}", t.bid, t.ask),
                Err(e) => println!("   tick failed: {e}"),
            }
        }
        Err(e) => println!("FAILED: {e}"),
    }
}
