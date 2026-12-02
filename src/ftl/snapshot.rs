use std::io::{self, Read, Write};

use super::{FlashImage, Ftl, NandGeometry, BLOCK_BYTES};

const MAGIC: &[u8; 8] = b"IOFTL\0\0\x01";
const UNMAPPED: u32 = u32::MAX;

impl FlashImage {
    /// Save geometry, physical page state, and the logical map together.
    pub fn write_snapshot(&self, mut out: impl Write) -> io::Result<()> {
        let geometry = self.nand.geometry();
        out.write_all(MAGIC)?;
        for entry in [
            self.map.len(),
            geometry.erase_blocks(),
            geometry.pages_per_erase_block(),
        ] {
            write_index(&mut out, entry)?;
        }

        for page in 0..geometry.physical_pages() {
            if let Some(bytes) = self.nand.read(page) {
                out.write_all(&[1])?;
                out.write_all(bytes.as_ref())?;
            } else {
                out.write_all(&[0])?;
            }
        }
        for lba in 0..self.map.len() {
            match self.map.location(lba) {
                Some(page) => write_index(&mut out, page)?,
                None => out.write_all(&UNMAPPED.to_be_bytes())?,
            }
        }
        Ok(())
    }

    /// Load one image of the expected geometry, rejecting partial or invalid images.
    pub fn read_snapshot(
        mut input: impl Read,
        logical_blocks: usize,
        geometry: NandGeometry,
    ) -> io::Result<Self> {
        let mut magic = [0; MAGIC.len()];
        input.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(invalid("unsupported flash snapshot format"));
        }
        if read_index(&mut input)? as usize != logical_blocks
            || read_index(&mut input)? as usize != geometry.erase_blocks()
            || read_index(&mut input)? as usize != geometry.pages_per_erase_block()
        {
            return Err(invalid("flash snapshot geometry does not match"));
        }

        let mut image = Ftl::with_geometry(logical_blocks, geometry)?.power_cut();
        for page in 0..geometry.physical_pages() {
            let mut state = [0];
            input.read_exact(&mut state)?;
            match state[0] {
                0 => {}
                1 => {
                    let mut data = Box::new([0; BLOCK_BYTES]);
                    input.read_exact(data.as_mut())?;
                    image.nand.program(page, data)?;
                }
                _ => return Err(invalid("invalid physical page state in flash snapshot")),
            }
        }

        let mut used = vec![false; geometry.physical_pages()];
        for lba in 0..logical_blocks {
            let page = read_index(&mut input)?;
            if page == UNMAPPED {
                continue;
            }
            let page = page as usize;
            if used.get(page) != Some(&false) || image.nand.read(page).is_none() {
                return Err(invalid("invalid logical mapping in flash snapshot"));
            }
            used[page] = true;
            image.map.replace(lba, page);
        }
        if input.read(&mut [0])? != 0 {
            return Err(invalid("trailing data in flash snapshot"));
        }
        Ok(image)
    }
}

fn write_index(out: &mut impl Write, index: usize) -> io::Result<()> {
    let value = u32::try_from(index)
        .ok()
        .filter(|&v| v != UNMAPPED)
        .ok_or_else(|| invalid("flash snapshot index exceeds the format limit"))?;
    out.write_all(&value.to_be_bytes())
}

fn read_index(input: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_programmed_pages_and_mapping() {
        let geometry = NandGeometry::new(4, 4).unwrap();
        let mut ftl = Ftl::with_geometry(8, geometry).unwrap();
        let mut trace = Vec::new();
        ftl.write(0, Box::new([0x11; BLOCK_BYTES]), &mut trace)
            .unwrap();
        ftl.write(0, Box::new([0x22; BLOCK_BYTES]), &mut trace)
            .unwrap();
        ftl.flush(&mut trace);
        let image = ftl.power_cut();
        let mut encoded = Vec::new();
        image.write_snapshot(&mut encoded).unwrap();
        let decoded = FlashImage::read_snapshot(encoded.as_slice(), 8, geometry).unwrap();
        for page in 0..geometry.physical_pages() {
            assert_eq!(decoded.physical_page(page), image.physical_page(page));
        }
        for lba in 0..8 {
            assert_eq!(decoded.mapped_page(lba), image.mapped_page(lba));
        }

        assert!(FlashImage::read_snapshot(&encoded[..encoded.len() - 1], 8, geometry).is_err());
        let end = encoded.len();
        encoded[end - 4..end].copy_from_slice(&(u32::MAX - 1).to_be_bytes());
        assert!(FlashImage::read_snapshot(encoded.as_slice(), 8, geometry).is_err());
    }
}
