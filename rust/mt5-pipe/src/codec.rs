//! Framing for the terminal's pipe protocol.
//!
//! A request is one write: `[u32 len][u32 cmd][args...]`, where `len` counts
//! everything after itself. A string argument carries its length in UTF-16
//! code units, not bytes.

/// One argument in a request.
pub enum Arg<'a> {
    U32(u32),
    Str(&'a str),
}

/// Encode a request, length prefix included, ready to write to the pipe.
pub fn encode_request(cmd: u32, args: &[Arg]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(16);
    payload.extend_from_slice(&cmd.to_le_bytes());
    for arg in args {
        match arg {
            Arg::U32(v) => payload.extend_from_slice(&v.to_le_bytes()),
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
