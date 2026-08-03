/// Extract Apple's auto-generated voice message transcript from an attributedBody blob.
///
/// iOS stores the Siri transcript inside the NSArchiver streamtyped blob under the
/// "IMAudioTranscription" key. After the key name there are 8 variable header bytes
/// (6 fixed NSArchiver framing bytes + 2 length/type bytes), then ASCII text until
/// the first non-printable byte.
pub fn extract_audio_transcript(data: &[u8]) -> Option<String> {
    const MARKER: &[u8] = b"IMAudioTranscription";
    const SKIP: usize = 8;

    let idx = data.windows(MARKER.len()).position(|w| w == MARKER)?;
    let start = idx + MARKER.len() + SKIP;
    if start >= data.len() {
        return None;
    }
    let end = data[start..]
        .iter()
        .position(|&b| b < 0x20 || b > 0x7e)
        .map(|p| start + p)
        .unwrap_or(data.len());
    let text = std::str::from_utf8(&data[start..end]).ok()?.trim().to_string();
    if text.len() > 5 { Some(text) } else { None }
}

/// Extract plain text from iMessage attributedBody (NSKeyedArchiver/typedstream blob).
///
/// The text lives after the "NSString" class marker as a length-prefixed UTF-8 string.
/// Marker 0x2b (+) = 1-byte length, 0x2a (*) = 4-byte little-endian length.
/// NSKeyedArchiver typedstream decoder for iMessage attributedBody blobs.
pub fn extract_text(blob: &[u8]) -> Option<String> {
    if blob.len() < 20 {
        return None;
    }

    // Find "NSString" marker
    let ns_idx = blob.windows(8).position(|w| w == b"NSString")?;
    let search_start = ns_idx + 8;
    let search_end = (search_start + 20).min(blob.len());

    for i in search_start..search_end {
        let marker = blob[i];
        let (length, text_start) = if marker == 0x2b {
            // '+' = short string, 1-byte length
            if i + 1 >= blob.len() {
                continue;
            }
            (blob[i + 1] as usize, i + 2)
        } else if marker == 0x2a {
            // '*' = long string, 4-byte little-endian length
            if i + 5 > blob.len() {
                continue;
            }
            let len = u32::from_le_bytes([blob[i + 1], blob[i + 2], blob[i + 3], blob[i + 4]]) as usize;
            (len, i + 5)
        } else {
            continue;
        };

        if length > 0 && text_start + length <= blob.len() {
            if let Ok(s) = std::str::from_utf8(&blob[text_start..text_start + length]) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    None
}
