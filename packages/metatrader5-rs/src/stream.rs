//! Turning the terminal's poll-only pipe into a tick stream.
//!
//! The terminal never pushes: after a handshake it sends nothing unasked, and
//! there is no subscribe. What it does offer is a cursor — `copy_ticks_from`
//! returns every tick since a timestamp — and a round trip costing about 10µs,
//! so a poller can be exhaustive rather than a sampler.
//!
//! Polling `symbol_info_tick` instead would sample: any tick arriving between
//! two polls is simply gone, and no poll rate fixes that, it only shrinks the
//! window. A cursor cannot lose one.
//!
//! The cursor's unit is the millisecond, and a symbol can tick more than once
//! in a millisecond, so the boundary needs care: advancing past the cursor's
//! own millisecond drops the later ticks within it, while re-reading it
//! duplicates the earlier ones. This keeps the identity of what it has
//! already emitted at that one millisecond and filters on the way out.

use std::collections::HashSet;
use std::io::{Read, Write};

use crate::client::{Client, ClientError};
use crate::types::MqlTick;

/// How many ticks to ask for in one poll.
///
/// A quiet symbol returns a handful; this only bounds a catch-up after a
/// stall, where asking for everything would be a frame the cap refuses.
const BATCH: u32 = 4096;

/// A tick stream for one symbol, driven by polling a cursor.
pub struct TickStream<T: Read + Write> {
    client: Client<T>,
    symbol: String,
    cursor_msc: i64,
    /// Identities of ticks already emitted at exactly `cursor_msc`.
    emitted_at_cursor: HashSet<TickId>,
}

/// What distinguishes two ticks inside one millisecond.
type TickId = (i64, u64, u64, u64, u64, u32, u64);

fn id(t: &MqlTick) -> TickId {
    // The whole record, not just the quote. A fast instrument puts several
    // ticks in one millisecond, and some of them differ only in volume or
    // last: keying on bid/ask/flags alone drops those as duplicates. Two
    // byte-identical records in one millisecond remain indistinguishable,
    // which is a limit of the data rather than of this key.
    (
        t.time_msc,
        t.bid.to_bits(),
        t.ask.to_bits(),
        t.last.to_bits(),
        t.volume,
        t.flags,
        t.volume_real.to_bits(),
    )
}

impl<T: Read + Write> TickStream<T> {
    /// Start streaming from `from_msc`, in milliseconds.
    ///
    /// Prime this with the latest tick's `time_msc` unless a replay is wanted:
    /// an old cursor asks the terminal for the whole interval since.
    pub fn new(client: Client<T>, symbol: &str, from_msc: i64) -> Self {
        Self {
            client,
            symbol: symbol.to_string(),
            cursor_msc: from_msc,
            emitted_at_cursor: HashSet::new(),
        }
    }

    /// The newest millisecond this stream has emitted.
    pub fn cursor_msc(&self) -> i64 {
        self.cursor_msc
    }

    /// Every tick that is new since the last call.
    ///
    /// Empty is the ordinary answer for a quiet symbol, not a fault.
    pub fn poll(&mut self) -> Result<Vec<MqlTick>, ClientError> {
        let batch = self
            .client
            .copy_ticks_from(&self.symbol, self.cursor_msc, BATCH)?;

        let mut fresh = Vec::new();
        for t in batch {
            if t.time_msc < self.cursor_msc {
                continue; // older than we asked for
            }
            if t.time_msc == self.cursor_msc && self.emitted_at_cursor.contains(&id(&t)) {
                continue; // already emitted within the boundary millisecond
            }
            fresh.push(t);
        }

        if let Some(newest) = fresh.iter().map(|t| t.time_msc).max() {
            if newest > self.cursor_msc {
                // The boundary moved, so the old identities no longer apply.
                self.cursor_msc = newest;
                self.emitted_at_cursor.clear();
            }
            for t in fresh.iter().filter(|t| t.time_msc == self.cursor_msc) {
                self.emitted_at_cursor.insert(id(t));
            }
        }
        Ok(fresh)
    }

    /// Borrow the connection, for a caller that must act on what it polled.
    ///
    /// A tick-driven strategy sends its orders down the same pipe it reads
    /// ticks from. `into_client` consumes the stream, which would discard the
    /// de-duplication state that stops the next poll re-emitting ticks already
    /// acted on, so acting on a tick must not require giving the stream up.
    pub fn client_mut(&mut self) -> &mut Client<T> {
        &mut self.client
    }

    /// Give the connection back, for a caller that is done streaming.
    pub fn into_client(self) -> Client<T> {
        self.client
    }
}
