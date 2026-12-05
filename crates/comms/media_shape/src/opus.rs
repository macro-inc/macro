/// Ogg/Opus length in whole seconds: the last page's granule position at
/// Opus's fixed 48 kHz, less the stream's pre-skip.
pub fn opus_seconds(bytes: &[u8]) -> Option<u32> {
    let head = bytes.windows(8).position(|window| window == b"OpusHead")?;
    let pre_skip: [u8; 2] = bytes.get(head + 10..head + 12)?.try_into().ok()?;
    let pre_skip = u64::from(u16::from_le_bytes(pre_skip));
    let last_page = bytes.windows(4).rposition(|window| window == b"OggS")?;
    let granule: [u8; 8] = bytes.get(last_page + 6..last_page + 14)?.try_into().ok()?;
    let samples = u64::from_le_bytes(granule).checked_sub(pre_skip)?;
    u32::try_from((samples + 24_000) / 48_000).ok()
}
