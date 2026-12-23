//! Short names for texts, to see whether something changed.

/// A short name for a text (FNV-1a). It must stay the same in later versions: the database keeps it.
pub fn fingerprint(text: &str) -> String {
    let mix = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325, mix);
    format!("{hash:016x}-{}", text.len())
}
