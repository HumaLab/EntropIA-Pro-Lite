//! ADTS frame walk for the interview audio: AAC-LC, one consistent stream.
//!
//! Same rules as the reference validator (`spec/tools/validate-package.py`,
//! `AdtsStreamScanner`): syncword, zero layer bits, LC profile, one sample
//! rate and channel count for the whole stream. Bytes left after the last
//! whole frame are reported, never skipped.

const SAMPLE_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// What a whole stream turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdtsInfo {
    pub frames: u64,
    pub sample_rate: u32,
    pub channels: u8,
    /// `frames × 1024 × 1000 / sample_rate`, rounded to the millisecond.
    pub duration_ms: u64,
    pub trailing_bytes: usize,
}

/// Incremental scanner fed in chunks.
#[derive(Default)]
pub struct AdtsScanner {
    buf: Vec<u8>,
    frames: u64,
    samples: u64,
    sample_rate: Option<u32>,
    channels: Option<u8>,
    error: Option<String>,
}

impl AdtsScanner {
    pub fn feed(&mut self, chunk: &[u8]) -> Result<(), String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.buf.extend_from_slice(chunk);
        if let Err(error) = self.drain() {
            self.error = Some(error.clone());
            return Err(error);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<AdtsInfo, String> {
        if let Some(error) = self.error {
            return Err(error);
        }
        self.drain()?;
        let (Some(rate), Some(channels)) = (self.sample_rate, self.channels) else {
            return Err("no complete ADTS frame found".to_string());
        };
        if self.frames == 0 {
            return Err("no complete ADTS frame found".to_string());
        }
        let rate = u64::from(rate);
        // Half up, as `int(x + 0.5)` does for these positive values.
        let duration_ms = (self.samples * 2000 + rate) / (2 * rate);
        Ok(AdtsInfo {
            frames: self.frames,
            sample_rate: rate as u32,
            channels,
            duration_ms,
            trailing_bytes: self.buf.len(),
        })
    }

    fn drain(&mut self) -> Result<(), String> {
        let mut at = 0usize;
        let result = loop {
            let buf = &self.buf[at..];
            if buf.len() < 7 {
                break Ok(());
            }
            if buf[0] != 0xFF || (buf[1] & 0xF0) != 0xF0 {
                if self.frames == 0 {
                    break Err("invalid syncword".to_string());
                }
                break Ok(());
            }
            if buf[1] & 0x06 != 0 {
                break Err("invalid layer bits".to_string());
            }
            let header_len = if buf[1] & 0x01 == 1 { 7 } else { 9 };
            if buf.len() < header_len {
                break Ok(());
            }
            if (buf[2] >> 6) & 0x03 != 1 {
                break Err("profile is not LC".to_string());
            }
            let rate_index = usize::from((buf[2] >> 2) & 0x0F);
            let Some(&rate) = SAMPLE_RATES.get(rate_index) else {
                break Err("invalid sample rate index".to_string());
            };
            let channels = ((buf[2] & 0x01) << 2) | (buf[3] >> 6);
            let frame_length = (usize::from(buf[3] & 0x03) << 11)
                | (usize::from(buf[4]) << 3)
                | (usize::from(buf[5]) >> 5);
            if frame_length < header_len {
                break Err("frame too short".to_string());
            }
            if buf.len() < frame_length {
                break Ok(());
            }
            let blocks = u64::from(buf[6] & 0x03);
            match (self.sample_rate, self.channels) {
                (None, _) | (_, None) => {
                    self.sample_rate = Some(rate);
                    self.channels = Some(channels);
                }
                (Some(known_rate), Some(known_channels)) => {
                    if known_rate != rate || known_channels != channels {
                        break Err("inconsistent stream".to_string());
                    }
                }
            }
            self.frames += 1;
            self.samples += (blocks + 1) * 1024;
            at += frame_length;
        };
        self.buf.drain(..at);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One ADTS frame of `len` bytes: AAC-LC, 48 kHz, mono, no CRC.
    pub(crate) fn frame(len: usize) -> Vec<u8> {
        let mut out = vec![0u8; len];
        out[0] = 0xFF;
        out[1] = 0xF1;
        out[2] = (1 << 6) | (3 << 2); // LC, 48 kHz, channel high bit 0
        out[3] = (1 << 6) | ((len >> 11) as u8 & 0x03); // mono
        out[4] = (len >> 3) as u8;
        out[5] = ((len & 0x07) as u8) << 5 | 0x1F;
        out[6] = 0xFC;
        out
    }

    #[test]
    fn counts_frames_across_chunks_and_rounds_the_duration() {
        let stream: Vec<u8> = (0..10).flat_map(|_| frame(20)).collect();
        let mut scanner = AdtsScanner::default();
        for chunk in stream.chunks(13) {
            scanner.feed(chunk).unwrap();
        }
        let info = scanner.finish().unwrap();
        assert_eq!(info.frames, 10);
        assert_eq!((info.sample_rate, info.channels), (48000, 1));
        // 10 × 1024 / 48 = 213.33 ms.
        assert_eq!(info.duration_ms, 213);
        assert_eq!(info.trailing_bytes, 0);
    }

    #[test]
    fn bytes_after_the_last_frame_are_trailing() {
        let mut stream = frame(20);
        stream.extend_from_slice(&[1, 2, 3]);
        let mut scanner = AdtsScanner::default();
        scanner.feed(&stream).unwrap();
        assert_eq!(scanner.finish().unwrap().trailing_bytes, 3);
    }

    #[test]
    fn a_stream_that_is_not_adts_is_refused() {
        let mut scanner = AdtsScanner::default();
        assert_eq!(
            scanner.feed(b"RIFF....WAVEfmt ").unwrap_err(),
            "invalid syncword"
        );
    }
}
