use metatrader5::naming::{pipe_name_for_terminal, terminal_digest};

/// A real terminal at this path published a pipe with this exact digest, and
/// the computation was observed producing it. The pair is the fixture: change
/// either and the test stops proving anything.
const EXE: &str = r"C:\Metatrader-5\terminal64.exe";
const DIGEST: &str = "65A91B3383EF08271F71F9016EEB4FEC4839F67EA2C6CF66A3A702FB5329EDE7";

#[test]
fn reproduces_the_digest_of_a_known_terminal() {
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
        terminal_digest(r"c:\metatrader-5\TERMINAL64.EXE"),
        terminal_digest(EXE)
    );
}

#[test]
fn an_already_prefixed_path_is_not_prefixed_twice() {
    assert_eq!(
        terminal_digest(r"\\?\C:\Metatrader-5\terminal64.exe"),
        DIGEST
    );
}

#[test]
fn the_extension_is_part_of_the_input() {
    // Dropping .exe was what made the first capture look wrong: the hash is
    // fed incrementally and the tail arrived in a second call.
    assert_ne!(terminal_digest(r"C:\Metatrader-5\terminal64"), DIGEST);
}

#[test]
fn a_different_directory_is_a_different_pipe() {
    assert_ne!(terminal_digest(r"C:\MT5-alt\terminal64.exe"), DIGEST);
}
