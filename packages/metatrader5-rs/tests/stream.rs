mod common;
use common::unhex;
use metatrader5::client::Client;
use metatrader5::stream::TickStream;
use std::io::{self, Read, Write};

/// Replays a scripted sequence of pipe replies so cursor behaviour can be
/// tested without a terminal.
struct Scripted {
    replies: Vec<Vec<u8>>,
    pending: Vec<u8>,
}

impl Scripted {
    fn new(frames: Vec<String>) -> Self {
        // Each reply is served as a length then a body, the way the pipe does.
        let mut replies = Vec::new();
        for f in frames {
            let body = unhex(&f);
            replies.push((body.len() as u32).to_le_bytes().to_vec());
            replies.push(body);
        }
        replies.reverse();
        Self {
            replies,
            pending: Vec::new(),
        }
    }
}

impl Read for Scripted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            self.pending = self
                .replies
                .pop()
                .ok_or_else(|| io::Error::other("script ended"))?;
        }
        let n = buf.len().min(self.pending.len());
        buf[..n].copy_from_slice(&self.pending[..n]);
        self.pending.drain(..n);
        Ok(n)
    }
}

impl Write for Scripted {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One MqlTick, 60 bytes packed, at a given millisecond and bid.
fn tick(time_msc: i64, bid: f64) -> String {
    let mut b = Vec::new();
    b.extend_from_slice(&(time_msc / 1000).to_le_bytes()); // time, seconds
    b.extend_from_slice(&bid.to_le_bytes()); // bid
    b.extend_from_slice(&(bid + 0.00008).to_le_bytes()); // ask
    b.extend_from_slice(&0f64.to_le_bytes()); // last
    b.extend_from_slice(&0u64.to_le_bytes()); // volume
    b.extend_from_slice(&time_msc.to_le_bytes()); // time_msc
    b.extend_from_slice(&6u32.to_le_bytes()); // flags
    b.extend_from_slice(&0f64.to_le_bytes()); // volume_real
    assert_eq!(b.len(), 60);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A copy_ticks_from reply (cmd 104, status 1) carrying these ticks.
fn ticks_reply(ticks: &[String]) -> String {
    let mut s = String::from("68000000").to_string();
    s.push_str("01000000");
    s.push_str(&format!("{:08x}", (ticks.len() as u32).swap_bytes()));
    for t in ticks {
        s.push_str(t);
    }
    s
}

#[test]
fn each_tick_is_emitted_exactly_once_across_overlapping_polls() {
    // Poll 1 returns ms 1000 and 1001. Poll 2 re-reports 1001 (the cursor
    // millisecond, which the terminal includes) and adds 1002.
    let s = Scripted::new(vec![
        ticks_reply(&[tick(1000, 1.07), tick(1001, 1.071)]),
        ticks_reply(&[tick(1001, 1.071), tick(1002, 1.072)]),
    ]);
    let mut stream = TickStream::new(Client::with_transport(s), "EURUSD", 1000);

    let first = stream.poll().expect("first poll");
    assert_eq!(first.len(), 2);
    let second = stream.poll().expect("second poll");
    assert_eq!(
        second.len(),
        1,
        "the re-reported boundary tick must not repeat"
    );
    assert_eq!(second[0].time_msc, 1002);
}

#[test]
fn two_ticks_in_the_same_millisecond_are_both_emitted() {
    // The cursor is milliseconds, so this is the case that loses data if the
    // cursor simply advances past its own millisecond.
    let s = Scripted::new(vec![
        ticks_reply(&[tick(2000, 1.07)]),
        ticks_reply(&[tick(2000, 1.07), tick(2000, 1.075)]),
    ]);
    let mut stream = TickStream::new(Client::with_transport(s), "EURUSD", 2000);

    assert_eq!(stream.poll().unwrap().len(), 1);
    let second = stream.poll().unwrap();
    assert_eq!(second.len(), 1, "the second tick at the same ms is new");
    assert_eq!(second[0].bid, 1.075);
}

#[test]
fn a_poll_with_nothing_new_emits_nothing() {
    let s = Scripted::new(vec![ticks_reply(&[])]);
    let mut stream = TickStream::new(Client::with_transport(s), "EURUSD", 3000);
    assert!(stream.poll().unwrap().is_empty());
}

#[test]
fn the_cursor_advances_to_the_newest_tick_seen() {
    let s = Scripted::new(vec![ticks_reply(&[tick(4000, 1.07), tick(4050, 1.071)])]);
    let mut stream = TickStream::new(Client::with_transport(s), "EURUSD", 4000);
    stream.poll().unwrap();
    assert_eq!(stream.cursor_msc(), 4050);
}

/// One MqlTick with an explicit volume, to make two records in the same
/// millisecond differ only in that field.
fn tick_with_volume(time_msc: i64, bid: f64, volume: u64) -> String {
    let mut b = Vec::new();
    b.extend_from_slice(&(time_msc / 1000).to_le_bytes());
    b.extend_from_slice(&bid.to_le_bytes());
    b.extend_from_slice(&(bid + 0.00008).to_le_bytes());
    b.extend_from_slice(&0f64.to_le_bytes());
    b.extend_from_slice(&volume.to_le_bytes());
    b.extend_from_slice(&time_msc.to_le_bytes());
    b.extend_from_slice(&6u32.to_le_bytes());
    b.extend_from_slice(&0f64.to_le_bytes());
    assert_eq!(b.len(), 60);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn a_later_tick_in_the_same_millisecond_is_not_mistaken_for_a_duplicate() {
    // Poll 1 sees one tick at t. Poll 2 re-reports it, as the terminal always
    // does for the cursor millisecond, and adds a second tick at the same t
    // that differs only in volume.
    //
    // The identity key decides what happens next. Keyed on
    // (time_msc, bid, ask, flags) the new tick is indistinguishable from the
    // old one and is dropped - a real tick lost, and only ever when ticks
    // share a millisecond, which is when the market is busiest.
    let t = 1_700_000_000_000;
    let s = Scripted::new(vec![
        ticks_reply(&[tick_with_volume(t, 1.07, 1)]),
        ticks_reply(&[tick_with_volume(t, 1.07, 1), tick_with_volume(t, 1.07, 7)]),
    ]);
    let mut stream = TickStream::new(Client::with_transport(s), "X", t);

    let first = stream.poll().unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].volume, 1);

    let second = stream.poll().unwrap();
    assert_eq!(
        second.len(),
        1,
        "the second tick at this millisecond is new"
    );
    assert_eq!(second[0].volume, 7, "and it is the one with the new volume");
}
