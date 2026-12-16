//! The two record types the terminal returns, laid out as it sends them.
//!
//! Both are 60 bytes on the wire with no padding between fields.

use crate::codec::CodecError;

/// One tick, as `MqlTick`.
#[derive(Debug, Clone, Copy, PartialEq)]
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
