//! Deriving a terminal's pipe name from its executable path.
//!
//! The terminal names its pipe after a digest of its own executable path, and
//! computes it on every connection rather than storing it anywhere. The rule
//! was recovered by watching the computation — hooking the terminal's calls
//! into Windows CNG — after roughly 530 guessed hash candidates had failed.
//!
//! This matters most inside a Wine prefix, where the pipe namespace cannot be
//! listed: `NtOpenFile` on `\??\pipe\` succeeds but `NtQueryDirectoryFile`
//! returns `STATUS_BAD_DEVICE_TYPE`, measured under wine-12.0-rc2. Process
//! enumeration is a different API and does work there, so this is the fallback
//! path rather than the only one - but it is the only way to reach a terminal
//! the process list cannot see.
//!
//! Pure computation, so it holds on any platform.

use sha2::{Digest, Sha256};

const PREFIX: &str = r"\\?\";
const PIPE_DIR: &str = r"\\.\pipe\";
const NAME_PREFIX: &str = "MT5.Terminal.";

/// The 64 uppercase hex digits a terminal at `exe_path` will use.
///
/// `exe_path` is the full path to `terminal64.exe`, extension included: the
/// extension is part of the hashed input.
pub fn terminal_digest(exe_path: &str) -> String {
    let lower = exe_path.to_lowercase();
    let full = if lower.starts_with(PREFIX) {
        lower
    } else {
        format!("{PREFIX}{lower}")
    };
    let utf16: Vec<u8> = full.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let digest = Sha256::digest(utf16);
    digest.iter().map(|b| format!("{b:02X}")).collect()
}

/// The full pipe name a terminal at `exe_path` will publish.
pub fn pipe_name_for_terminal(exe_path: &str) -> String {
    format!("{PIPE_DIR}{NAME_PREFIX}{}", terminal_digest(exe_path))
}
