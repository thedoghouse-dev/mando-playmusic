//! Symphonia 0.5 recognizes only Opus families 0 and 1 in Ogg.
//! Present a stereo layout to the packet reader, retaining the untouched
//! OpusHead for our decoder. Page offsets and granule positions stay intact.
use super::*;
use std::io::{Read, Seek, SeekFrom};
use symphonia::core::{
    checksum::Crc32,
    io::{MediaSource, Monitor},
};

struct Overlay {
    file: File,
    page: Vec<u8>,
    pos: u64,
}
impl Read for Overlay {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        if self.pos < self.page.len() as u64 {
            let rest = &self.page[self.pos as usize..];
            let count = n.min(rest.len());
            buf[..count].copy_from_slice(&rest[..count]);
        }
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for Overlay {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.pos = self.file.seek(p)?;
        Ok(self.pos)
    }
}
impl MediaSource for Overlay {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.file.byte_len()
    }
}
fn checksum(page: &[u8]) -> [u8; 4] {
    let mut crc = Crc32::new(0);
    crc.process_buf_bytes(page);
    crc.crc().to_le_bytes()
}
pub(super) fn open(mut file: File) -> Result<(Box<dyn MediaSource>, Option<Vec<u8>>)> {
    let mut page = vec![0; 27];
    file.read_exact(&mut page)?;
    if page.starts_with(b"OggS") && page[5] & 2 != 0 {
        let start = 27 + page[26] as usize;
        page.resize(start, 0);
        file.read_exact(&mut page[27..])?;
        let size = page[27..].iter().map(|&v| v as usize).sum::<usize>();
        page.resize(start + size, 0);
        file.read_exact(&mut page[start..])?;
        let head = &page[start..];
        if head.starts_with(b"OpusHead") && matches!(head.get(18), Some(2 | 3 | 255)) {
            if page[27..start]
                .split_last()
                .is_none_or(|(&end, rest)| end == 255 || rest.iter().any(|&n| n != 255))
            {
                return Err("Invalid Opus ID page".into());
            }
            let original = head.to_vec();
            let mut stored = [0; 4];
            stored.copy_from_slice(&page[22..26]);
            page[22..26].fill(0);
            if checksum(&page) != stored {
                return Err("Invalid Opus ID checksum".into());
            }
            page[start + 9] = 2;
            page[start + 18] = 0;
            let crc = checksum(&page);
            page[22..26].copy_from_slice(&crc);
            file.rewind()?;
            return Ok((Box::new(Overlay { file, page, pos: 0 }), Some(original)));
        }
    }
    file.rewind()?;
    Ok((Box::new(file), None))
}
