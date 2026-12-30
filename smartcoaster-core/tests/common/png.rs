// Copyright (C) 2026 Paul Hampson
//
// This program is free software: you can redistribute it and/or modify it under
// the terms of the GNU General Public License version 3 as  published by the
// Free Software Foundation.
//
// This program is distributed in the hope that it will be useful, but WITHOUT
// ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
// FOR A PARTICULAR PURPOSE.  See the GNU General Public License for more
// details.
//
// You should have received a copy of the GNU General Public License along with
// this program.  If not, see <https://www.gnu.org/licenses/>.

//! PNG files of up to four colours, without compression. A screen is about 1.2 KB.

const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
const INDEXED_COLOUR: u8 = 3;
const LAST_STORED_BLOCK: u8 = 1;

/// An image whose pixels are positions in a list of colours.
pub struct Image<'a> {
    pub width: usize,
    pub colours: &'a [[u8; 3]],
    pub pixels: Vec<u8>,
}

impl Image<'_> {
    pub fn to_png(&self) -> Vec<u8> {
        assert_eq!(self.pixels.len() % self.width, 0, "the last row is short");
        let height = self.pixels.len() / self.width;
        let bits = match self.colours.len() {
            0..=2 => 1,
            3..=4 => 2,
            count => panic!("{count} colours are too many"),
        };

        let mut header = Vec::new();
        header.extend((self.width as u32).to_be_bytes());
        header.extend((height as u32).to_be_bytes());
        header.extend([bits, INDEXED_COLOUR, 0, 0, 0]);

        let mut rows = Vec::new();
        for row in self.pixels.chunks(self.width) {
            rows.push(0); // no filter
            for pixels in row.chunks(8 / bits as usize) {
                let byte = pixels.iter().fold(0, |byte, p| byte << bits | p);
                let missing = 8 / bits as usize - pixels.len();
                rows.push(byte << (missing * bits as usize));
            }
        }

        let mut png = SIGNATURE.to_vec();
        add_chunk(&mut png, b"IHDR", &header);
        add_chunk(&mut png, b"PLTE", self.colours.as_flattened());
        add_chunk(&mut png, b"IDAT", &zlib_stored(&rows));
        add_chunk(&mut png, b"IEND", &[]);
        png
    }
}

fn add_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let checked_from = png.len();
    png.extend(kind);
    png.extend(data);
    let crc = crc32(&png[checked_from..]);
    png.extend(crc.to_be_bytes());
}

/// Wraps data in the zlib format, uncompressed.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut stream = vec![0x78, 0x01];
    let mut blocks = data.chunks(u16::MAX as usize).peekable();
    while let Some(block) = blocks.next() {
        let is_last = blocks.peek().is_none();
        stream.push(if is_last { LAST_STORED_BLOCK } else { 0 });
        stream.extend((block.len() as u16).to_le_bytes());
        stream.extend((!(block.len() as u16)).to_le_bytes());
        stream.extend(block);
    }
    stream.extend(adler32(data).to_be_bytes());
    stream
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            crc >> 1 ^ if crc & 1 == 1 { 0xEDB8_8320 } else { 0 }
        })
    })
}

fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.iter().fold((1, 0), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65521;
        (a, (b + a) % 65521)
    });
    b << 16 | a
}
