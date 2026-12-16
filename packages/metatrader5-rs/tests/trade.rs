//! The trade request encoder, against the offsets a live capture established.
//!
//! Field values here are invented; the offsets are what the capture proved.

use metatrader5::constants::{OrderFilling, OrderTime, OrderType, TradeAction};
use metatrader5::trade::*;

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn f64_at(b: &[u8], o: usize) -> f64 {
    f64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn str_at(b: &[u8], o: usize) -> String {
    let u: Vec<u16> = b[o..o + 64]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&x| x != 0)
        .collect();
    String::from_utf16_lossy(&u)
}

#[test]
fn every_field_lands_on_its_captured_offset() {
    let req = TradeRequest {
        action: TradeAction::Pending,
        magic: 424242,
        order: 555,
        symbol: "EURUSD".into(),
        volume: 0.07,
        price: 1.11,
        stoplimit: 2.22,
        sl: 3.33,
        tp: 4.44,
        deviation: 13,
        order_type: OrderType::SellLimit,
        type_filling: OrderFilling::Return,
        type_time: OrderTime::Day,
        expiration: 1_800_000_000,
        comment: "rustprobe".into(),
        position: 777,
        position_by: 888,
    };
    let b = req.encode();

    assert_eq!(b.len(), TRADE_REQUEST_LEN);
    assert_eq!(u32_at(&b, 0), 5, "action");
    assert_eq!(u64_at(&b, 4), 424242, "magic");
    assert_eq!(u64_at(&b, 12), 555, "order");
    assert_eq!(str_at(&b, 20), "EURUSD", "symbol");
    assert_eq!(f64_at(&b, 84), 0.07, "volume");
    assert_eq!(f64_at(&b, 92), 1.11, "price");
    assert_eq!(f64_at(&b, 100), 2.22, "stoplimit");
    assert_eq!(f64_at(&b, 108), 3.33, "sl");
    assert_eq!(f64_at(&b, 116), 4.44, "tp");
    assert_eq!(u64_at(&b, 124), 13, "deviation");
    assert_eq!(u32_at(&b, 132), 3, "type");
    // These two held the same value in the first capture and were only told
    // apart by a second one that gave them different values.
    assert_eq!(u32_at(&b, 136), 2, "type_filling");
    assert_eq!(u32_at(&b, 140), 1, "type_time");
    assert_eq!(u64_at(&b, 144), 1_800_000_000, "expiration");
    assert_eq!(str_at(&b, 152), "rustprobe", "comment");
    assert_eq!(u64_at(&b, 216), 777, "position");
    assert_eq!(u64_at(&b, 224), 888, "position_by");
}

#[test]
fn a_long_comment_is_truncated_rather_than_overflowing() {
    let req = TradeRequest {
        comment: "x".repeat(200),
        symbol: "y".repeat(200),
        position: 42,
        ..Default::default()
    };
    let b = req.encode();
    assert_eq!(b.len(), TRADE_REQUEST_LEN);
    // The field after each buffer must survive intact.
    assert_eq!(f64_at(&b, 84), 0.0, "the symbol buffer did not overflow");
    assert_eq!(u64_at(&b, 216), 42, "the comment buffer did not overflow");
    assert_eq!(str_at(&b, 152).len(), 31);
}

#[test]
fn a_market_order_defaults_to_fill_or_kill() {
    let req = TradeRequest::market("EURUSD", OrderType::Buy, 0.01, 1.07);
    let b = req.encode();
    assert_eq!(u32_at(&b, 0), TradeAction::Deal.as_u32());
    assert_eq!(u32_at(&b, 136), OrderFilling::Fok.as_u32());
    assert_eq!(u32_at(&b, 140), OrderTime::Gtc.as_u32());
    assert_eq!(f64_at(&b, 84), 0.01);
}

#[test]
fn a_close_names_the_position_it_closes() {
    // A hedging account opens a second position from an opposite order, so a
    // close that does not name a ticket silently doubles the exposure.
    let req = TradeRequest::close("EURUSD", 99, OrderType::Sell, 0.01, 1.07);
    assert_eq!(u64_at(&req.encode(), 216), 99);
}

#[test]
fn a_result_decodes_from_its_captured_offsets() {
    let mut p = vec![0u8; TRADE_RESULT_LEN];
    p[0..4].copy_from_slice(&10009u32.to_le_bytes());
    p[4..12].copy_from_slice(&1_111_111_111u64.to_le_bytes());
    p[12..20].copy_from_slice(&2_222_222_222u64.to_le_bytes());
    p[20..28].copy_from_slice(&0.07f64.to_le_bytes());
    p[28..36].copy_from_slice(&1.07066f64.to_le_bytes());
    p[36..44].copy_from_slice(&1.07058f64.to_le_bytes());
    p[44..52].copy_from_slice(&1.07066f64.to_le_bytes());
    for (i, u) in "Request executed".encode_utf16().enumerate() {
        p[52 + i * 2..54 + i * 2].copy_from_slice(&u.to_le_bytes());
    }
    p[116..120].copy_from_slice(&3_333_333_333u32.to_le_bytes());

    let r = decode_trade_result(&p).unwrap();
    assert!(r.is_done());
    assert_eq!(r.deal, 1_111_111_111);
    assert_eq!(r.order, 2_222_222_222);
    assert_eq!(r.volume, 0.07);
    assert_eq!(r.price, 1.07066);
    assert_eq!(r.bid, 1.07058);
    assert_eq!(r.comment, "Request executed");
    assert_eq!(r.request_id, 3_333_333_333);
}

#[test]
fn a_short_result_is_an_error() {
    assert!(decode_trade_result(&[0u8; TRADE_RESULT_LEN - 1]).is_err());
}

#[test]
fn a_refused_filling_mode_is_not_done() {
    let mut p = vec![0u8; TRADE_RESULT_LEN];
    p[0..4].copy_from_slice(&10030u32.to_le_bytes()); // unsupported filling mode
    assert!(!decode_trade_result(&p).unwrap().is_done());
}

/// A check result built from the offsets a live reply confirmed.
fn check_fixture() -> Vec<u8> {
    let mut b = vec![0u8; TRADE_CHECK_RESULT_LEN];
    b[0..4].copy_from_slice(&0u32.to_le_bytes());
    b[4..12].copy_from_slice(&2107.89f64.to_le_bytes());
    b[12..20].copy_from_slice(&2107.89f64.to_le_bytes());
    b[20..28].copy_from_slice(&0.0f64.to_le_bytes());
    b[28..36].copy_from_slice(&1.07f64.to_le_bytes());
    b[36..44].copy_from_slice(&2106.82f64.to_le_bytes());
    b[44..52].copy_from_slice(&196_999.065_420_560_7f64.to_le_bytes());
    for (i, ch) in "Done".encode_utf16().enumerate() {
        b[52 + i * 2..54 + i * 2].copy_from_slice(&ch.to_le_bytes());
    }
    b
}

#[test]
fn a_check_result_decodes_from_its_captured_offsets() {
    let r = decode_trade_check_result(&check_fixture()).unwrap();
    assert_eq!(r.retcode, 0);
    assert!(r.is_valid());
    assert_eq!(r.balance, 2107.89);
    assert_eq!(r.equity, 2107.89);
    assert_eq!(r.profit, 0.0);
    assert_eq!(r.margin, 1.07);
    assert_eq!(r.margin_free, 2106.82);
    assert_eq!(r.comment, "Done");
}

#[test]
fn the_check_result_offsets_satisfy_the_accounting_identities() {
    // These are what fixed the offsets: a wrong one cannot satisfy either.
    let r = decode_trade_check_result(&check_fixture()).unwrap();
    assert!(
        (r.margin_free - (r.balance - r.margin)).abs() < 0.005,
        "margin_free should be balance - margin"
    );
    assert!(
        (r.margin_level - (r.equity / r.margin * 100.0)).abs() < 1.0,
        "margin_level should be equity / margin * 100"
    );
}

#[test]
fn a_nonzero_check_retcode_is_not_valid() {
    let mut b = check_fixture();
    b[0..4].copy_from_slice(&10_013u32.to_le_bytes());
    assert!(!decode_trade_check_result(&b).unwrap().is_valid());
}

#[test]
fn a_short_check_result_is_an_error() {
    assert!(decode_trade_check_result(&[0u8; TRADE_CHECK_RESULT_LEN - 1]).is_err());
}
