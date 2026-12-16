mod common;
use common::{unhex, OneByteAtATime};
use mt5_pipe::codec::{parse_response, read_response, CodecError};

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
