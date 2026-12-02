use io_journey::ftl::FlashImage;
use io_journey::nand::NandGeometry;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

pub(crate) fn load(
    directory: &Path,
    blocks: usize,
    geometry: NandGeometry,
) -> io::Result<Option<FlashImage>> {
    let path = directory.join("flash.img");
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => {
            let file = File::open(path)?;
            FlashImage::read_snapshot(BufReader::new(file), blocks, geometry)
                .map(Some)
                .map_err(|error| io::Error::new(error.kind(), format!("flash.img: {error}")))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "flash.img must be a regular file",
        )),
        Err(error) => Err(error),
    }
}

pub(crate) fn save(directory: &Path, image: &FlashImage) -> io::Result<()> {
    let next = directory.join(format!("flash.next-{}", std::process::id()));
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    let result = (|| {
        let mut writer = BufWriter::new(file);
        image.write_snapshot(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        fs::rename(&next, directory.join("flash.img"))?;
        File::open(directory)?.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(&next);
    }
    result
}
