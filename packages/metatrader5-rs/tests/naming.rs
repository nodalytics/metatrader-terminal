use metatrader5::naming::{pipe_name_for_terminal, terminal_digest};

/// MetaTrader's own default install path, and the digest this crate derives
/// for it.
///
/// This pins the computation so it cannot drift - change the algorithm and
/// this fails - but it is this crate's output, not a pipe name observed in the
/// wild, so on its own it would only prove the function agrees with itself.
/// What proves the algorithm matches MetaTrader's is
/// `the_derived_pipe_name_matches_one_the_terminal_published` in `live.rs`,
/// which asks a running terminal for its own path and checks the name derived
/// from it against the pipes actually published. That test needs no path in
/// this repository, which is where the evidence belongs.
const EXE: &str = r"C:\Program Files\MetaTrader 5\terminal64.exe";
const DIGEST: &str = "781AEDD6B227148DB36F632AFAB710BBA441CCEA07ED9EF5BC7B94FAED25BD12";

#[test]
fn reproduces_the_digest_for_the_default_install_path() {
    assert_eq!(terminal_digest(EXE), DIGEST);
}

#[test]
fn builds_the_full_pipe_name() {
    assert_eq!(
        pipe_name_for_terminal(EXE),
        format!(r"\\.\pipe\MT5.Terminal.{DIGEST}")
    );
}

#[test]
fn the_path_is_lowercased_before_hashing() {
    // The terminal lowercases, so case in the caller's path cannot matter.
    assert_eq!(
        terminal_digest(r"c:\PROGRAM FILES\metatrader 5\TERMINAL64.EXE"),
        terminal_digest(EXE)
    );
}

#[test]
fn an_already_prefixed_path_is_not_prefixed_twice() {
    assert_eq!(
        terminal_digest(r"\\?\C:\Program Files\MetaTrader 5\terminal64.exe"),
        DIGEST
    );
}

#[test]
fn the_extension_is_part_of_the_input() {
    // Dropping .exe was what made the first capture look wrong: the hash is
    // fed incrementally and the tail arrived in a second call.
    assert_ne!(
        terminal_digest(r"C:\Program Files\MetaTrader 5\terminal64"),
        DIGEST
    );
}

#[test]
fn a_different_directory_is_a_different_pipe() {
    assert_ne!(terminal_digest(r"C:\MT5-alt\terminal64.exe"), DIGEST);
}
