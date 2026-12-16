mod common;
use common::unhex;
use metatrader5::client::cmd;
use metatrader5::codec::{encode_request, Arg};
use metatrader5::types::{decode_book, BookType, BOOK_RECORD_LEN};

/// Captured from the real terminal: market_book_add("EURUSD"). The request
/// side is observable even where the venue refuses the subscription, so this
/// is ground truth, not a guess.
const CAPTURED_ADD: &str = "14000000bf00000006000000450055005200550053004400";

#[test]
fn a_book_request_matches_the_captured_bytes() {
    let got = encode_request(cmd::MARKET_BOOK_ADD, &[Arg::Str("EURUSD")]);
    assert_eq!(common::hex(&got), CAPTURED_ADD);
}

#[test]
fn the_three_book_commands_are_consecutive() {
    assert_eq!(
        (
            cmd::MARKET_BOOK_ADD,
            cmd::MARKET_BOOK_RELEASE,
            cmd::MARKET_BOOK_GET
        ),
        (191, 192, 193)
    );
}

#[test]
fn a_book_record_is_packed_to_28_bytes() {
    // type u32 + price f64 + volume i64 + volume_dbl f64, no padding: the
    // same packing MqlTick proves by putting an f64 at offset 56.
    assert_eq!(BOOK_RECORD_LEN, 28);
}

#[test]
fn decodes_two_levels_of_a_book() {
    // count=2, then: SELL at 1.07050 vol 5, BUY at 1.07040 vol 3.
    let payload = unhex(
        "02000000\
         01000000 7b14ae47e17a f13f 0500000000000000 0000000000001440\
         02000000 cdcccccccc4c f13f 0300000000000000 0000000000000840"
            .replace(' ', "")
            .as_str(),
    );
    let book = decode_book(&payload).expect("a well-formed book must decode");
    assert_eq!(book.len(), 2);
    assert_eq!(book[0].book_type, BookType::Sell);
    assert_eq!(book[1].book_type, BookType::Buy);
    assert_eq!(book[0].volume, 5);
    assert_eq!(book[1].volume, 3);
    assert!(
        book[0].price > book[1].price,
        "a sell level sits above a buy level"
    );
}

#[test]
fn an_empty_book_is_not_an_error() {
    // What this venue actually returns: a subscription it refused still
    // answers with a well-formed, empty array.
    assert_eq!(decode_book(&unhex("00000000")).unwrap().len(), 0);
}

#[test]
fn a_truncated_book_errors_rather_than_panicking() {
    assert!(decode_book(&unhex("0200000001000000")).is_err());
}

#[test]
fn an_unknown_book_type_is_preserved_not_guessed() {
    let payload = unhex(&format!("01000000{}{}", "63000000", "00".repeat(24)));
    let book = decode_book(&payload).unwrap();
    assert_eq!(book[0].book_type, BookType::Unknown(99));
}
