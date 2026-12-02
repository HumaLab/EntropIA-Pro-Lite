//! JPEG marker-structure walk, the same as the reference validator's
//! `JpegStreamScanner`: SOI signature, every header segment, the SOF size,
//! the entropy-coded data (only `FF 00`, restart markers and EOI may follow an
//! `FF`) and nothing after EOI. The importer then decodes the whole image
//! (`decodes`), which the reference validator cannot do.

/// How a JPEG failed the walk; each maps to one error code of the contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpegError {
    /// No `FF D8` at the start: `content_extension_mismatch`.
    NoSignature(String),
    /// Cut before its end: `jpeg_truncated`.
    Truncated(String),
    /// Broken in the middle: `jpeg_corrupt`.
    Corrupt(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Header,
    Entropy,
    Done,
}

/// Body bytes of a segment larger than this are skipped as they stream.
const BIG_SEGMENT: usize = 1024 * 1024;

const SOF: [u8; 13] = [
    0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF,
];

pub struct JpegScanner {
    buf: Vec<u8>,
    pos: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    state: State,
    after_eoi: bool,
    pending_skip: usize,
    carry_ff: bool,
    soi_done: bool,
}

impl Default for JpegScanner {
    fn default() -> Self {
        Self {
            buf: Vec::new(),
            pos: 0,
            width: None,
            height: None,
            state: State::Header,
            after_eoi: false,
            pending_skip: 0,
            carry_ff: false,
            soi_done: false,
        }
    }
}

impl JpegScanner {
    /// Width × height from the first SOF, once seen.
    pub fn pixels(&self) -> Option<u64> {
        Some(u64::from(self.width?) * u64::from(self.height?))
    }

    pub fn feed(&mut self, chunk: &[u8], eof: bool) -> Result<(), JpegError> {
        self.buf.extend_from_slice(chunk);
        match self.state {
            State::Header => self.drain_header(eof)?,
            State::Entropy => self.drain_entropy(eof)?,
            State::Done => {
                if !chunk.is_empty() {
                    self.after_eoi = true;
                }
            }
        }
        if eof {
            self.check_tail()?;
        }
        Ok(())
    }

    fn consume(&mut self, count: usize) {
        self.buf.drain(..count);
        self.pos += count as u64;
    }

    fn discard_skip(&mut self, eof: bool) -> Result<bool, JpegError> {
        if self.pending_skip > 0 {
            let drop = self.pending_skip.min(self.buf.len());
            self.consume(drop);
            self.pending_skip -= drop;
            if self.pending_skip > 0 {
                if eof {
                    return Err(JpegError::Truncated("cut inside segment".into()));
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn drain_header(&mut self, eof: bool) -> Result<(), JpegError> {
        if !self.soi_done {
            if self.buf.len() < 2 {
                if eof {
                    return Err(JpegError::Truncated("file shorter than SOI".into()));
                }
                return Ok(());
            }
            if self.buf[0] != 0xFF || self.buf[1] != 0xD8 {
                return Err(JpegError::NoSignature("missing JPEG SOI".into()));
            }
            self.consume(2);
            self.soi_done = true;
        }
        loop {
            if !self.discard_skip(eof)? {
                return Ok(());
            }
            if self.buf.len() < 2 {
                if eof {
                    return Err(JpegError::Truncated("cut inside marker header".into()));
                }
                return Ok(());
            }
            let pos = self.pos;
            if self.buf[0] != 0xFF {
                return Err(JpegError::Corrupt(format!(
                    "invalid marker sequence at offset {pos}"
                )));
            }
            let code = self.buf[1];
            if code == 0xFF {
                self.consume(1);
                continue;
            }
            if code == 0x00 {
                return Err(JpegError::Corrupt(format!(
                    "stuffed zero outside scan at offset {pos}"
                )));
            }
            if code == 0xD9 {
                self.consume(2);
                self.state = State::Done;
                if !self.buf.is_empty() {
                    self.after_eoi = true;
                    let rest = self.buf.len();
                    self.consume(rest);
                }
                return Ok(());
            }
            if code == 0xD8 {
                return Err(JpegError::Corrupt(format!(
                    "unexpected SOI at offset {pos}"
                )));
            }
            if code == 0x01 {
                return Err(JpegError::Corrupt(format!(
                    "reserved TEM marker at offset {pos}"
                )));
            }
            if (0xD0..=0xD7).contains(&code) {
                self.consume(2);
                continue;
            }
            if self.buf.len() < 4 {
                if eof {
                    return Err(JpegError::Truncated("cut inside segment length".into()));
                }
                return Ok(());
            }
            let seg_len = (usize::from(self.buf[2]) << 8) | usize::from(self.buf[3]);
            if seg_len < 2 {
                return Err(JpegError::Corrupt(format!(
                    "bad segment length at offset {pos}"
                )));
            }
            let total = 2 + seg_len;
            if self.buf.len() >= total {
                if SOF.contains(&code) && self.width.is_none() {
                    if seg_len < 8 {
                        return Err(JpegError::Corrupt(format!(
                            "bad SOF length at offset {pos}"
                        )));
                    }
                    let height = (u32::from(self.buf[5]) << 8) | u32::from(self.buf[6]);
                    let width = (u32::from(self.buf[7]) << 8) | u32::from(self.buf[8]);
                    if width == 0 || height == 0 {
                        return Err(JpegError::Corrupt("empty SOF dimensions".into()));
                    }
                    self.width = Some(width);
                    self.height = Some(height);
                }
                self.consume(total);
                if code == 0xDA {
                    self.state = State::Entropy;
                    return Ok(());
                }
                continue;
            }
            if total > BIG_SEGMENT {
                self.consume(4);
                self.pending_skip += total - 4;
                continue;
            }
            if eof {
                return Err(JpegError::Truncated(format!(
                    "cut inside segment at offset {pos}"
                )));
            }
            return Ok(());
        }
    }

    fn drain_entropy(&mut self, eof: bool) -> Result<(), JpegError> {
        let data = std::mem::take(&mut self.buf);
        let n = data.len();
        let mut i = 0usize;
        if self.carry_ff {
            self.carry_ff = false;
            if n == 0 {
                if eof {
                    return Err(JpegError::Truncated("cut after escape byte".into()));
                }
                // Nothing new: the 0xFF is still pending.
                self.carry_ff = true;
                return Ok(());
            }
            self.pos += 2;
            let next = data[0];
            if next == 0xD9 {
                if n > 1 {
                    self.after_eoi = true;
                }
                self.pos += (n - 1) as u64;
                self.state = State::Done;
                return Ok(());
            }
            if !(next == 0x00 || (0xD0..=0xD7).contains(&next)) {
                return Err(JpegError::Corrupt(format!(
                    "invalid marker 0xFF{next:02X} in entropy data"
                )));
            }
            i = 1;
        }
        while i < n {
            let Some(offset) = data[i..].iter().position(|&byte| byte == 0xFF) else {
                self.pos += (n - i) as u64;
                return Ok(());
            };
            let at = i + offset;
            self.pos += offset as u64;
            if at + 1 >= n {
                self.carry_ff = true;
                return Ok(());
            }
            let next = data[at + 1];
            self.pos += 2;
            if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                i = at + 2;
                continue;
            }
            if next == 0xD9 {
                let rest = n - (at + 2);
                if rest > 0 {
                    self.after_eoi = true;
                }
                self.pos += rest as u64;
                self.state = State::Done;
                return Ok(());
            }
            return Err(JpegError::Corrupt(format!(
                "invalid marker 0xFF{next:02X} in entropy data"
            )));
        }
        Ok(())
    }

    fn check_tail(&self) -> Result<(), JpegError> {
        match self.state {
            State::Done if self.after_eoi => {
                Err(JpegError::Corrupt("trailing bytes after EOI".into()))
            }
            State::Done => Ok(()),
            State::Entropy if self.carry_ff => {
                Err(JpegError::Truncated("cut after escape byte".into()))
            }
            _ => Err(JpegError::Truncated("missing EOI".into())),
        }
    }
}

/// Decode the whole image, within the same memory budget the app decodes
/// with. Damage that only flips coefficients shows up here and nowhere else.
pub fn decodes(bytes: &[u8]) -> Result<(), String> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(bytes: &[u8]) -> Result<JpegScanner, JpegError> {
        let mut scanner = JpegScanner::default();
        for chunk in bytes.chunks(7) {
            scanner.feed(chunk, false)?;
        }
        scanner.feed(&[], true)?;
        Ok(scanner)
    }

    fn tiny_jpeg() -> Vec<u8> {
        let mut out = Vec::new();
        image::DynamicImage::new_rgb8(3, 2)
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        out
    }

    #[test]
    fn a_real_jpeg_walks_and_decodes() {
        let bytes = tiny_jpeg();
        let scanner = scan(&bytes).unwrap();
        assert_eq!((scanner.width, scanner.height), (Some(3), Some(2)));
        decodes(&bytes).unwrap();
    }

    #[test]
    fn a_cut_jpeg_is_truncated_and_trailing_bytes_are_corrupt() {
        let bytes = tiny_jpeg();
        assert!(matches!(
            scan(&bytes[..bytes.len() - 2]),
            Err(JpegError::Truncated(_))
        ));
        let mut tail = bytes.clone();
        tail.push(0);
        assert!(matches!(scan(&tail), Err(JpegError::Corrupt(_))));
        assert!(matches!(scan(b"GIF89a"), Err(JpegError::NoSignature(_))));
    }
}
