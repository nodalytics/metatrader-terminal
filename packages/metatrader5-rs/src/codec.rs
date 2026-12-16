//! Framing for the terminal's pipe protocol.
//!
//! A request is one write: `[u32 len][u32 cmd][args...]`, where `len` counts
//! everything after itself. A string argument carries its length in UTF-16
//! code units, not bytes.

/// One argument in a request.
pub enum Arg<'a> {
    U32(u32),
    I64(i64),
    F64(f64),
    /// A single byte, as `symbol_select`'s enable flag is sent.
    U8(u8),
    Str(&'a str),
    /// A pre-encoded structure, copied in as-is.
    ///
    /// A trade request is a packed 232-byte record rather than a list of
    /// arguments, so it is built separately and passed through whole.
    Raw(&'a [u8]),
}

/// Encode a request, length prefix included, ready to write to the pipe.
pub fn encode_request(cmd: u32, args: &[Arg]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(16);
    payload.extend_from_slice(&cmd.to_le_bytes());
    for arg in args {
        match arg {
            Arg::U32(v) => payload.extend_from_slice(&v.to_le_bytes()),
            Arg::I64(v) => payload.extend_from_slice(&v.to_le_bytes()),
            Arg::F64(v) => payload.extend_from_slice(&v.to_le_bytes()),
            Arg::U8(v) => payload.push(*v),
            Arg::Raw(b) => payload.extend_from_slice(b),
            Arg::Str(s) => {
                let units: Vec<u16> = s.encode_utf16().collect();
                payload.extend_from_slice(&(units.len() as u32).to_le_bytes());
                for unit in units {
                    payload.extend_from_slice(&unit.to_le_bytes());
                }
            }
        }
    }
    let mut out = Vec::with_capacity(payload.len() + 4);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out
}

/// What a response carries once its framing is stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub cmd: u32,
    pub status: u32,
    pub payload: Vec<u8>,
}

/// Why a frame could not be read or decoded.
#[derive(Debug)]
pub enum CodecError {
    /// A frame ended before its header was complete.
    Short,
    /// The terminal answered with a status other than success.
    Status(u32),
    /// A payload was shorter than the structure it claims to hold.
    Truncated,
    /// A length prefix asked for more than any real frame needs.
    TooLarge(usize),
    Io(std::io::Error),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Short => write!(f, "frame ended before its header was complete"),
            Self::Status(s) => write!(f, "terminal returned status {s}"),
            Self::Truncated => write!(f, "payload shorter than the structure it holds"),
            Self::TooLarge(n) => {
                write!(f, "frame claims {n} bytes, over the {MAX_FRAME_LEN} limit")
            }
            Self::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for CodecError {}

impl From<std::io::Error> for CodecError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

const SUCCESS: u32 = 1;

/// The largest frame worth believing.
///
/// The venue caps a history request at 200,000 bars of 60 bytes, so a real
/// reply stays well under this. The point is to refuse a corrupt or hostile
/// length prefix before handing it to the allocator: in this process a crash
/// takes the venue down with it.
pub const MAX_FRAME_LEN: usize = 64 * 1024 * 1024;

/// Whether a pipe name is a terminal's: the prefix and exactly 64 hex digits.
///
/// Anything local can publish a name beginning `MT5.Terminal.`; requiring the
/// full shape means a squatter has to at least look like the real thing.
pub fn is_terminal_pipe_name(name: &str) -> bool {
    let Some(digest) = name.strip_prefix("MT5.Terminal.") else {
        return false;
    };
    digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit())
}

/// Decode a response body: `[u32 cmd][u32 status][payload]`.
pub fn parse_response(body: &[u8]) -> Result<Response, CodecError> {
    if body.len() < 8 {
        return Err(CodecError::Short);
    }
    let cmd = u32::from_le_bytes(body[0..4].try_into().unwrap());
    let status = u32::from_le_bytes(body[4..8].try_into().unwrap());
    if status != SUCCESS {
        return Err(CodecError::Status(status));
    }
    Ok(Response {
        cmd,
        status,
        payload: body[8..].to_vec(),
    })
}

/// Read one response: a 4-byte length, then exactly that many bytes.
///
/// A single `read` may return less than asked for, so both reads loop.
pub fn read_response<R: std::io::Read>(r: &mut R) -> Result<Response, CodecError> {
    let mut len_buf = [0u8; 4];
    read_exact_or_short(r, &mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME_LEN {
        return Err(CodecError::TooLarge(len));
    }
    let mut body = vec![0u8; len];
    read_exact_or_short(r, &mut body)?;
    parse_response(&body)
}

fn read_exact_or_short<R: std::io::Read>(r: &mut R, buf: &mut [u8]) -> Result<(), CodecError> {
    let mut filled = 0;
    while filled < buf.len() {
        match r.read(&mut buf[filled..])? {
            0 => return Err(CodecError::Short),
            n => filled += n,
        }
    }
    Ok(())
}
