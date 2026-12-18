//! Synthetic fixtures only.
//!
//! The layouts were recovered from live responses, but a live response also
//! carries an account number, a server and a strategy comment. Every fixture
//! here is built field by field from invented values, so the offsets are
//! asserted without any captured bytes entering the repository.

use metatrader5::structs::*;

/// Writes a string as the wire does: fixed width, NUL padded, UTF-16LE.
fn put_str(buf: &mut [u8], off: usize, width: usize, s: &str) {
    let units: Vec<u16> = s.encode_utf16().collect();
    assert!(
        units.len() * 2 <= width,
        "fixture string exceeds its buffer"
    );
    for (i, u) in units.iter().enumerate() {
        buf[off + i * 2..off + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
}

fn put_f64(buf: &mut [u8], off: usize, v: f64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

fn put_u32(buf: &mut [u8], off: usize, v: u32) {
    buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn put_u64(buf: &mut [u8], off: usize, v: u64) {
    buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
}

#[test]
fn an_account_decodes_from_its_offsets() {
    let mut p = vec![0u8; ACCOUNT_INFO_LEN];
    p[0..8].copy_from_slice(&7_654_321i64.to_le_bytes());
    put_u32(&mut p, 12, 500); // leverage
    p[24] = 1; // trade_allowed
    put_f64(&mut p, 35, 1234.56); // balance
    put_f64(&mut p, 59, 1300.00); // equity: the fourth double
    put_str(&mut p, 147, 256, "Fixture Account");
    put_str(&mut p, 531, 64, "USD");

    let a = decode_account_info(&p).unwrap();
    assert_eq!(a.login, 7_654_321);
    assert_eq!(a.leverage, 500);
    assert!(a.trade_allowed);
    assert_eq!(a.balance, 1234.56);
    assert_eq!(a.equity, 1300.00);
    assert_eq!(a.name, "Fixture Account");
    assert_eq!(a.currency, "USD");
}

#[test]
fn a_short_account_payload_is_an_error() {
    assert!(decode_account_info(&vec![0u8; ACCOUNT_INFO_LEN - 1]).is_err());
}

#[test]
fn the_terminal_build_is_the_first_field() {
    // Not the package's field order: build is declared tenth and sent first.
    let mut p = vec![0u8; TERMINAL_INFO_LEN];
    put_u32(&mut p, 0, 6411);
    p[6] = 1; // connected
    p[3161] = 1; // notifications_enabled, the final byte
    put_u32(&mut p, 12, 100_000); // maxbars
    put_str(&mut p, 41 + 520, 520, "Fixture Terminal");
    put_str(&mut p, 41 + 2 * 520, 520, "English");

    let t = decode_terminal_info(&p).unwrap();
    assert_eq!(t.build, 6411);
    assert!(t.connected);
    assert!(t.notifications_enabled);
    assert_eq!(t.maxbars, 100_000);
    assert_eq!(t.name, "Fixture Terminal");
    assert_eq!(t.language, "English");
}

#[test]
fn an_order_array_splits_into_fixed_records() {
    let mut p = vec![0u8; 4 + 2 * ORDER_RECORD_LEN];
    put_u32(&mut p, 0, 2);
    for (i, (ticket, price)) in [(111u64, 1.2345f64), (222, 2.3456)].iter().enumerate() {
        let r = 4 + i * ORDER_RECORD_LEN;
        put_u64(&mut p, r, *ticket);
        put_f64(&mut p, r + 108, *price);
        put_str(&mut p, r + 148, 64, "TESTPAIR");
    }
    let os = decode_orders(&p).unwrap();
    assert_eq!(os.len(), 2);
    assert_eq!(os[0].ticket, 111);
    assert_eq!(os[1].ticket, 222);
    assert_eq!(os[1].price_open, 2.3456);
    assert_eq!(os[0].symbol, "TESTPAIR");
}

#[test]
fn a_position_decodes_from_its_offsets() {
    let mut p = vec![0u8; 4 + POSITION_RECORD_LEN];
    put_u32(&mut p, 0, 1);
    let r = 4;
    put_u64(&mut p, r, 999);
    p[r + 8..r + 16].copy_from_slice(&1_700_000_000i64.to_le_bytes());
    put_f64(&mut p, r + 64, 0.01); // volume
    put_f64(&mut p, r + 72, 1.0702); // price_open
    put_f64(&mut p, r + 120, -0.13); // profit
    put_str(&mut p, r + 128, 64, "TESTPAIR");

    let ps = decode_positions(&p).unwrap();
    assert_eq!(ps.len(), 1);
    assert_eq!(ps[0].ticket, 999);
    assert_eq!(ps[0].time, 1_700_000_000);
    assert_eq!(ps[0].volume, 0.01);
    assert_eq!(ps[0].price_open, 1.0702);
    assert_eq!(ps[0].profit, -0.13);
    assert_eq!(ps[0].symbol, "TESTPAIR");
}

#[test]
fn a_deal_array_carries_both_sides_of_a_round_trip() {
    let mut p = vec![0u8; 4 + 2 * DEAL_RECORD_LEN];
    put_u32(&mut p, 0, 2);
    for (i, entry) in [0u32, 1].iter().enumerate() {
        let r = 4 + i * DEAL_RECORD_LEN;
        put_u64(&mut p, r, 500 + i as u64);
        put_u32(&mut p, r + 36, *entry);
        put_f64(&mut p, r + 60, 0.01);
        put_f64(&mut p, r + 68, 1.07 + i as f64 * 0.001);
        put_str(&mut p, r + 108, 64, "TESTPAIR");
    }
    put_f64(&mut p, 4 + DEAL_RECORD_LEN + 92, -0.07); // the closing deal's profit

    let ds = decode_deals(&p).unwrap();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0].entry, 0);
    assert_eq!(ds[1].entry, 1);
    assert_eq!(ds[1].profit, -0.07);
    assert_eq!(ds[0].profit, 0.0);
    assert_eq!(ds[1].symbol, "TESTPAIR");
}

#[test]
fn a_count_larger_than_the_body_is_an_error() {
    // A wire-supplied count must never drive a read past the payload.
    let mut p = vec![0u8; 4 + DEAL_RECORD_LEN];
    put_u32(&mut p, 0, 9999);
    assert!(decode_deals(&p).is_err());
}

#[test]
fn an_empty_array_decodes_to_nothing() {
    // A flat account answers positions_get with a bare count of zero.
    assert_eq!(decode_positions(&0u32.to_le_bytes()).unwrap().len(), 0);
}

#[test]
fn a_string_stops_at_its_nul_and_ignores_the_padding() {
    let mut p = vec![0u8; 4 + POSITION_RECORD_LEN];
    put_u32(&mut p, 0, 1);
    put_str(&mut p, 4 + 128, 64, "AB");
    // Junk after the terminator must not leak into the value.
    p[4 + 128 + 10] = b'X';
    assert_eq!(decode_positions(&p).unwrap()[0].symbol, "AB");
}

#[test]
fn a_symbol_decodes_from_its_three_blocks() {
    let mut p = vec![0u8; SYMBOL_INFO_LEN];
    p[0] = 1; // custom, a single-byte bool
    p[5] = 1; // select
    put_u32(&mut p, 67, 12); // spread, inside the integer block
    put_f64(&mut p, 145, 1.07001); // bid, the first double
    put_f64(&mut p, 153, 1.07250); // bidhigh
    put_str(&mut p, 753, 32, "EUR"); // currency_base
    put_str(&mut p, 2929, 64, "TESTPAIR"); // name is LAST on the wire

    let s = decode_symbol_info(&p).unwrap();
    assert!(s.custom);
    assert!(s.select);
    assert_eq!(s.spread, 12);
    assert_eq!(s.bid, 1.07001);
    assert_eq!(s.bidhigh, 1.07250);
    assert_eq!(s.currency_base, "EUR");
    assert_eq!(s.name, "TESTPAIR");
}

#[test]
fn the_symbol_layout_tiles_its_payload() {
    // name is the final field and ends exactly at the payload's end; a gap
    // or an overlap here would mean a wrong buffer width somewhere.
    assert_eq!(2929 + 64, SYMBOL_INFO_LEN);
}

#[test]
fn a_symbols_reply_decodes_every_record() {
    // symbols_get is the heaviest reply in the protocol; what matters is that
    // the count and the stride agree, since a wrong stride silently returns
    // the right number of wrong symbols.
    let mut p = 2u32.to_le_bytes().to_vec();
    for name in ["AAA", "BBB"] {
        let mut rec = vec![0u8; SYMBOL_INFO_LEN];
        for (i, ch) in name.encode_utf16().enumerate() {
            rec[2929 + i * 2..2931 + i * 2].copy_from_slice(&ch.to_le_bytes());
        }
        p.extend_from_slice(&rec);
    }
    let out = decode_symbols(&p).unwrap();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].name, "AAA");
    assert_eq!(
        out[1].name, "BBB",
        "the second record read at the wrong stride"
    );
}

#[test]
fn a_symbols_reply_one_byte_short_is_an_error() {
    let mut p = 1u32.to_le_bytes().to_vec();
    p.extend_from_slice(&vec![0u8; SYMBOL_INFO_LEN - 1]);
    assert!(decode_symbols(&p).is_err());
}

#[test]
fn a_position_reads_swap_from_the_slot_that_carries_it() {
    // The record holds one more numeric slot than the package exposes, and both
    // candidates read zero in every capture, so no fixture built from a capture
    // could tell them apart. A position held across a rollover did: charged
    // -0.11, offset 112 held -0.11 and 104 held zero.
    //
    // The decoy at 104 is the whole point - reading the wrong slot reports
    // every position as swap-free, which looks like a venue that charges no
    // swap rather than like a bug.
    let mut p = vec![0u8; 4 + POSITION_RECORD_LEN];
    put_u32(&mut p, 0, 1);
    let r = 4;
    put_f64(&mut p, r + 96, 1.07292); // price_current
    put_f64(&mut p, r + 104, 7.77); // the spare slot: a decoy
    put_f64(&mut p, r + 112, -0.11); // swap
    put_f64(&mut p, r + 120, 5.44); // profit

    let ps = decode_positions(&p).unwrap();
    assert_eq!(ps[0].price_current, 1.07292);
    assert_eq!(ps[0].swap, -0.11, "swap comes from offset 112, not 104");
    assert_eq!(ps[0].profit, 5.44);
}

#[test]
fn a_record_longer_than_this_crate_expects_is_an_error() {
    // The failure this prevents is the worst shape a trading client has: not a
    // crash and not an error, but a position whose ticket, volume and profit
    // all read zero because every record after the first was sliced at a stale
    // offset. A flatten-by-ticket routine then targets ticket 0, and a risk
    // check reads a live position as flat.
    //
    // A terminal build that adds one field to the record is all it takes. The
    // count still agrees; only the stride has moved. ClientError::PayloadSize
    // already states this principle - "decoding it would invent plausible
    // data" - and it must hold for arrays too, not just single structures.
    let grown = POSITION_RECORD_LEN + 8;
    let mut p = vec![0u8; 4 + 2 * grown];
    put_u32(&mut p, 0, 2);
    // A ticket in each record, at the offset the GROWN layout would use.
    put_u64(&mut p, 4, 9000);
    put_u64(&mut p, 4 + grown, 9001);

    let err = decode_positions(&p);
    assert!(
        err.is_err(),
        "a body that is not exactly count x record_len must be refused, but it \
         decoded to {:?}",
        err.map(|v| v.iter().map(|p| p.ticket).collect::<Vec<_>>())
    );
}

#[test]
fn a_count_that_under_reports_the_body_is_an_error() {
    // The same check from the other side: a count of 1 against two records in
    // the body would silently drop the second.
    let mut p = vec![0u8; 4 + 2 * POSITION_RECORD_LEN];
    put_u32(&mut p, 0, 1);
    assert!(
        decode_positions(&p).is_err(),
        "a short count must not drop records"
    );
}
