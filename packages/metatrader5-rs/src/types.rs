//! The two record types the terminal returns, laid out as it sends them.
//!
//! Both are 60 bytes on the wire with no padding between fields.

use crate::codec::CodecError;

/// One tick, as `MqlTick`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MqlTick {
    pub time: i64,
    pub bid: f64,
    pub ask: f64,
    pub last: f64,
    pub volume: u64,
    pub time_msc: i64,
    pub flags: u32,
    pub volume_real: f64,
}

/// One bar, as `MqlRates`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MqlRates {
    pub time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub tick_volume: u64,
    pub spread: u32,
    pub real_volume: u64,
}

/// The wire size of both records.
pub const RECORD_LEN: usize = 60;

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, at: 0 }
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let end = self.at + N;
        if end > self.b.len() {
            return Err(CodecError::Truncated);
        }
        let out: [u8; N] = self.b[self.at..end]
            .try_into()
            .map_err(|_| CodecError::Truncated)?;
        self.at = end;
        Ok(out)
    }

    fn i64(&mut self) -> Result<i64, CodecError> {
        Ok(i64::from_le_bytes(self.take::<8>()?))
    }

    fn u64(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_le_bytes(self.take::<8>()?))
    }

    fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_le_bytes(self.take::<4>()?))
    }

    fn f64(&mut self) -> Result<f64, CodecError> {
        Ok(f64::from_le_bytes(self.take::<8>()?))
    }
}

impl MqlTick {
    /// Decode one tick from exactly `RECORD_LEN` bytes.
    pub fn from_bytes(b: &[u8]) -> Result<Self, CodecError> {
        let mut c = Cursor::new(b);
        Ok(Self {
            time: c.i64()?,
            bid: c.f64()?,
            ask: c.f64()?,
            last: c.f64()?,
            volume: c.u64()?,
            time_msc: c.i64()?,
            flags: c.u32()?,
            volume_real: c.f64()?,
        })
    }
}

impl MqlRates {
    /// Decode one bar from exactly `RECORD_LEN` bytes.
    pub fn from_bytes(b: &[u8]) -> Result<Self, CodecError> {
        let mut c = Cursor::new(b);
        Ok(Self {
            time: c.i64()?,
            open: c.f64()?,
            high: c.f64()?,
            low: c.f64()?,
            close: c.f64()?,
            tick_volume: c.u64()?,
            spread: c.u32()?,
            real_volume: c.u64()?,
        })
    }
}

/// Decode a rates payload: `[u32 count][count x RECORD_LEN]`.
pub fn decode_rates(payload: &[u8]) -> Result<Vec<MqlRates>, CodecError> {
    if payload.len() < 4 {
        return Err(CodecError::Truncated);
    }
    let count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
    let body = &payload[4..];
    let needed = count.checked_mul(RECORD_LEN).ok_or(CodecError::Truncated)?;
    if body.len() < needed {
        return Err(CodecError::Truncated);
    }
    (0..count)
        .map(|i| MqlRates::from_bytes(&body[i * RECORD_LEN..(i + 1) * RECORD_LEN]))
        .collect()
}

/// One level of the depth of market.
///
/// Four fields, in the order the package's `BookInfo` reports them, packed
/// with no padding: 4 + 8 + 8 + 8. The packing is not a guess — `MqlTick`
/// places an `f64` at offset 56 directly after a `u32`, which only holds if
/// the protocol packs.
///
/// The field is `volume_dbl`, which is what the package calls it; the MQL5
/// documentation calls the same field `volume_real`.
///
/// Confirmed against a live book. A crypto symbol answered with 284 bytes -
/// a count of 10 and a stride of 28, which is this layout - and the first
/// record decoded as an ask at the price the tick reported, so the field
/// order and the packing are observed rather than inferred. Depth is
/// sporadic even where it is served, so an empty answer is ordinary.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MqlBookInfo {
    pub book_type: BookType,
    pub price: f64,
    pub volume: i64,
    pub volume_dbl: f64,
}

/// Which side a book level sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookType {
    Sell,
    Buy,
    SellMarket,
    BuyMarket,
    /// A value the terminal sent that this client does not know. Kept rather
    /// than mapped to a side, because guessing a side is worse than not
    /// knowing one.
    Unknown(u32),
}

impl From<u32> for BookType {
    fn from(v: u32) -> Self {
        match v {
            1 => Self::Sell,
            2 => Self::Buy,
            3 => Self::SellMarket,
            4 => Self::BuyMarket,
            other => Self::Unknown(other),
        }
    }
}

/// Bytes in one `MqlBookInfo` on the wire.
pub const BOOK_RECORD_LEN: usize = 28;

/// Decode a `[u32 count][count x MqlBookInfo]` payload.
pub fn decode_book(payload: &[u8]) -> Result<Vec<MqlBookInfo>, CodecError> {
    if payload.len() < 4 {
        return Err(CodecError::Truncated);
    }
    let count = u32::from_le_bytes(payload[..4].try_into().unwrap()) as usize;
    let body = &payload[4..];
    let needed = count
        .checked_mul(BOOK_RECORD_LEN)
        .ok_or(CodecError::Truncated)?;
    if body.len() < needed {
        return Err(CodecError::Truncated);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let mut c = Cursor::new(&body[i * BOOK_RECORD_LEN..]);
        out.push(MqlBookInfo {
            book_type: BookType::from(c.u32()?),
            price: c.f64()?,
            volume: c.i64()?,
            volume_dbl: c.f64()?,
        });
    }
    Ok(out)
}
