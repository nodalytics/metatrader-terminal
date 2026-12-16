mod common;
use common::hex;
use metatrader5::codec::{encode_request, Arg};

#[test]
fn encodes_the_handshake() {
    let got = encode_request(4, &[Arg::U32(3), Arg::Str("Python")]);
    assert_eq!(
        hex(&got),
        "1800000004000000030000000600000050007900740068006f006e00"
    );
}

#[test]
fn encodes_a_tick_request() {
    let got = encode_request(172, &[Arg::Str("EURUSD")]);
    assert_eq!(
        hex(&got),
        "14000000ac00000006000000450055005200550053004400"
    );
}

#[test]
fn encodes_a_rates_request() {
    let got = encode_request(
        108,
        &[Arg::Str("EURUSD"), Arg::U32(1), Arg::U32(0), Arg::U32(2)],
    );
    assert_eq!(
        hex(&got),
        "200000006c00000006000000450055005200550053004400010000000000000002000000"
    );
}

#[test]
fn counts_characters_not_bytes() {
    let got = encode_request(172, &[Arg::Str("é")]);
    assert_eq!(&hex(&got)[8..24], "ac00000001000000");
}
