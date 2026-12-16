mod common;
use common::{unhex, OneByteAtATime};
use metatrader5::codec::{parse_response, read_response, CodecError};

#[test]
fn parses_the_handshake_reply() {
    let r = parse_response(&unhex("04000000010000000b190000")).unwrap();
    assert_eq!((r.cmd, r.status), (4, 1));
    assert_eq!(u32::from_le_bytes(r.payload[..4].try_into().unwrap()), 6411);
}

#[test]
fn reads_a_length_prefixed_body_across_short_reads() {
    let wire = unhex("0c00000004000000010000000b190000");
    let mut r = OneByteAtATime::new(&wire);
    assert_eq!(read_response(&mut r).unwrap().cmd, 4);
}

#[test]
fn a_failing_status_is_an_error() {
    let err = parse_response(&unhex("ac00000000000000")).unwrap_err();
    assert!(matches!(err, CodecError::Status(0)));
}

#[test]
fn an_absurd_length_prefix_is_refused_before_allocating() {
    // 0xffffffff bytes: a corrupt or hostile server must not make us ask the
    // allocator for 4 GiB.
    let mut r = OneByteAtATime::new(&unhex("ffffffff"));
    assert!(matches!(
        read_response(&mut r),
        Err(CodecError::TooLarge(_))
    ));
}

#[test]
fn a_frame_at_the_limit_is_not_rejected_by_the_cap() {
    // The cap must sit above a full history reply (200,000 bars of 60 bytes),
    // so a header at the limit fails for a missing body, never for its size.
    let header = (metatrader5::codec::MAX_FRAME_LEN as u32).to_le_bytes();
    let mut r = OneByteAtATime::new(&header);
    assert!(matches!(read_response(&mut r), Err(CodecError::Short)));
    // A compile-time floor: lowering the cap below a full history reply
    // would break real calls, and this refuses to build if someone does.
    const { assert!(metatrader5::codec::MAX_FRAME_LEN > 200_000 * 60 + 12) };
}

#[test]
fn only_a_prefix_plus_64_hex_is_a_terminal_pipe() {
    use metatrader5::codec::is_terminal_pipe_name;
    let real = &format!("MT5.Terminal.{}", "0123456789abcdef".repeat(4));
    assert!(is_terminal_pipe_name(real));
    assert!(!is_terminal_pipe_name("MT5.Terminal.evil"));
    assert!(!is_terminal_pipe_name("MT5.Terminal."));
    assert!(!is_terminal_pipe_name(&format!(
        "MT5.Terminal.{}",
        "g".repeat(64)
    )));
    assert!(!is_terminal_pipe_name("NotTheTerminal"));
}
