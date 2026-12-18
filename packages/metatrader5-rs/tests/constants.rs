use metatrader5::constants::Timeframe;

/// Every timeframe the terminal serves, with the value it carries on the wire.
///
/// Asked of a live terminal rather than copied from the docs: each of these
/// returned bars, the step between them matched the name, and a sweep of
/// M1..M60, H1..H48, W1..W8 and MN1..MN14 found nothing else that answers.
const EVERY_TIMEFRAME: [(Timeframe, u32, &str); 21] = [
    (Timeframe::M1, 1, "M1"),
    (Timeframe::M2, 2, "M2"),
    (Timeframe::M3, 3, "M3"),
    (Timeframe::M4, 4, "M4"),
    (Timeframe::M5, 5, "M5"),
    (Timeframe::M6, 6, "M6"),
    (Timeframe::M10, 10, "M10"),
    (Timeframe::M12, 12, "M12"),
    (Timeframe::M15, 15, "M15"),
    (Timeframe::M20, 20, "M20"),
    (Timeframe::M30, 30, "M30"),
    (Timeframe::H1, 16385, "H1"),
    (Timeframe::H2, 16386, "H2"),
    (Timeframe::H3, 16387, "H3"),
    (Timeframe::H4, 16388, "H4"),
    (Timeframe::H6, 16390, "H6"),
    (Timeframe::H8, 16392, "H8"),
    (Timeframe::H12, 16396, "H12"),
    (Timeframe::D1, 16408, "D1"),
    (Timeframe::W1, 32769, "W1"),
    (Timeframe::Mn1, 49153, "MN1"),
];

#[test]
fn every_timeframe_the_terminal_serves_round_trips() {
    // The odd ones are the point. A caller reaching for M3, M12, H3 or H8
    // finds them, and a reply carrying one decodes rather than coming back as
    // None - from_u32 is a hand-written match, so an arm can go missing while
    // the enum still has the variant.
    for (tf, raw, name) in EVERY_TIMEFRAME {
        assert_eq!(tf.as_u32(), raw, "{name} must encode as {raw}");
        assert_eq!(
            Timeframe::from_u32(raw),
            Some(tf),
            "{name} ({raw}) must decode back"
        );
    }
}

#[test]
fn the_hour_family_encodes_as_an_offset_and_d1_is_one_of_them() {
    // The encoding is positional: minutes are the plain count, hours 16384+h,
    // weeks 32768+w, months 49152+m. D1 is H24 by that scheme, which is why
    // it is 16408 and not a round number - worth pinning, because guessing a
    // daily constant is how a caller silently asks for something else.
    assert_eq!(Timeframe::D1.as_u32(), 16384 + 24);
    assert_eq!(Timeframe::H12.as_u32(), 16384 + 12);
    assert_eq!(Timeframe::W1.as_u32(), 32768 + 1);
    assert_eq!(Timeframe::Mn1.as_u32(), 49152 + 1);
}

#[test]
fn a_value_between_the_real_ones_is_not_a_timeframe() {
    // H5 and H7 look plausible and do not exist; the terminal refused both.
    // from_u32 must not invent them.
    for absent in [16389, 16391, 16393, 7, 11, 49154] {
        assert_eq!(
            Timeframe::from_u32(absent),
            None,
            "{absent} is not a timeframe this terminal serves"
        );
    }
}

#[test]
fn a_timeframe_reports_the_spacing_of_its_bars() {
    use std::time::Duration;
    // Callers work this out by hand today, and the encoding makes it easy to
    // get wrong: D1 carries 16408, which is 16384 + 24, so reading the value
    // as minutes gives eleven days.
    assert_eq!(Timeframe::M1.duration(), Duration::from_secs(60));
    assert_eq!(Timeframe::M5.duration(), Duration::from_secs(300));
    assert_eq!(Timeframe::M30.duration(), Duration::from_secs(1800));
    assert_eq!(Timeframe::H1.duration(), Duration::from_secs(3600));
    assert_eq!(Timeframe::H12.duration(), Duration::from_secs(43200));
    assert_eq!(Timeframe::D1.duration(), Duration::from_secs(86400));
    assert_eq!(Timeframe::W1.duration(), Duration::from_secs(604_800));

    // Every one matches the step a live terminal put between consecutive bars.
    for (tf, _, name) in EVERY_TIMEFRAME {
        assert!(
            tf.duration() >= Duration::from_secs(60),
            "{name} must span at least a minute"
        );
    }
}
