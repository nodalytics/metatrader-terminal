mod common;
use common::unhex;
use metatrader5::codec::CodecError;
use metatrader5::types::{decode_rates, MqlTick};

const TICK: &str =
    "7481226b00000000cdafe600c11cf13f5ad3bce3141df13f00000000000000000000000000000000\
04b1c97ea2010000060000000000000000000000";

const TWO_BARS: &str = "020000003c81226b00000000904946cec21ef13fe6965643e21ef13feb56cf49ef1bf13f\
22fdf675e01cf13fa9000000000000000200000000000000000000007881226b0000000094c151f2ea1cf13f5abbed4273\
1df13f94c151f2ea1cf13f21e527d53e1df13f420000000000000003000000000000000000000000";

#[test]
fn decodes_a_captured_tick() {
    let t = MqlTick::from_bytes(&unhex(TICK)).unwrap();
    assert_eq!(t.time, 1797423476);
    assert!((t.bid - 1.06952).abs() < 1e-9);
    assert!((t.ask - 1.06960).abs() < 1e-9);
    assert_eq!(t.flags, 6);
    // time_msc must agree with time to the second, which pins the field
    // offsets independently of what the prices happened to be.
    assert_eq!(t.time_msc / 1000, t.time);
    assert!(t.ask > t.bid);
}

#[test]
fn decodes_two_captured_m1_bars() {
    let bars = decode_rates(&unhex(TWO_BARS)).unwrap();
    assert_eq!(bars.len(), 2);
    assert_eq!(bars[1].time - bars[0].time, 60);
    assert_eq!((bars[0].tick_volume, bars[0].spread), (169, 2));
    assert_eq!((bars[1].tick_volume, bars[1].spread), (66, 3));
}

#[test]
fn a_truncated_tick_errors_rather_than_panicking() {
    assert!(matches!(
        MqlTick::from_bytes(&unhex("7481226b")),
        Err(CodecError::Truncated)
    ));
}
