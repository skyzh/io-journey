#[path = "vm-block-export/persistence.rs"]
mod persistence;
#[path = "vm-block-export/protocol.rs"]
mod protocol;

use io_journey::ftl::Ftl;
use io_journey::nand::{NandGeometry, BLOCK_BYTES};
use io_journey::queue::{BlockQueue, Driver, Operation, Response, SubmitError};
use protocol::{
    get_u16, get_u32, get_u64, negotiate, simple_reply, CMD_DISC, CMD_FLUSH, CMD_READ, CMD_WRITE,
    EINVAL, MAX_REQUEST, REQUEST_MAGIC,
};
use std::io::{self, Read};
use std::num::NonZeroUsize;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

const EXPORT_BLOCKS: usize = 4096;
const EIO: u32 = 5;

#[derive(PartialEq, Eq)]
enum Recovery {
    None,
    Disconnect,
    Persistent,
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let (directory, recover) =
        match (args.next(), args.next(), args.next()) {
            (Some(directory), None, None) => (directory, Recovery::None),
            (Some(directory), Some(flag), None) if flag == "--recover-on-disconnect" => {
                (directory, Recovery::Disconnect)
            }
            (Some(directory), Some(flag), None) if flag == "--persistent" => {
                (directory, Recovery::Persistent)
            }
            _ => return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "usage: vm-block-export PRIVATE_DIRECTORY [--recover-on-disconnect|--persistent]",
            )),
        };
    let directory = PathBuf::from(directory);
    let metadata = directory.symlink_metadata()?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o777 != 0o700 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "socket directory must be a real directory with mode 0700",
        ));
    }

    let geometry = NandGeometry::new(384, 16)?;
    let storage = (recover == Recovery::Persistent).then_some(directory.as_path());
    let image = storage
        .map(|path| persistence::load(path, EXPORT_BLOCKS, geometry))
        .transpose()?
        .flatten();
    let ftl = match image {
        Some(image) => {
            let ftl = Ftl::open(image, &mut Vec::new())?;
            eprintln!("Loaded the last flushed flash.img");
            ftl
        }
        None => Ftl::with_geometry(EXPORT_BLOCKS, geometry)?,
    };
    let mut device = Some(BlockQueue::new(ftl, NonZeroUsize::MIN));
    let size = (EXPORT_BLOCKS * BLOCK_BYTES) as u64;
    let socket = directory.join("nand.sock");
    let listener = UnixListener::bind(&socket)?;
    let _cleanup = SocketCleanup(&socket);
    let implementation = if cfg!(feature = "learner-queue") {
        "learner"
    } else {
        "supplied"
    };
    println!(
        "Listening on {} ({implementation} implementation; 16 MiB; 4096-byte blocks)",
        socket.display()
    );
    for connection in listener.incoming() {
        let mut stream = connection?;
        match negotiate(&mut stream, size) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                eprintln!("NBD negotiation ended: {error}");
                continue;
            }
        }
        if let Err(error) = serve(
            &mut stream,
            device.as_mut().expect("open device"),
            size,
            storage,
        ) {
            eprintln!("NBD client disconnected: {error}");
        }
        if recover == Recovery::Disconnect {
            let image = device.take().expect("open device").power_cut();
            let mut trace = Vec::new();
            let ftl = Ftl::open(image, &mut trace)?;
            for entry in trace {
                eprintln!("{entry}");
            }
            eprintln!("Reopened the last flushed RAM image after disconnect");
            device = Some(BlockQueue::new(ftl, NonZeroUsize::MIN));
        }
    }
    Ok(())
}

struct SocketCleanup<'a>(&'a Path);

impl Drop for SocketCleanup<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

fn serve(
    stream: &mut UnixStream,
    device: &mut BlockQueue,
    size: u64,
    storage: Option<&Path>,
) -> io::Result<()> {
    loop {
        if get_u32(stream)? != REQUEST_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid request magic",
            ));
        }
        let flags = get_u16(stream)?;
        let command = get_u16(stream)?;
        let mut handle = [0; 8];
        stream.read_exact(&mut handle)?;
        let offset = get_u64(stream)?;
        let length = get_u32(stream)? as usize;
        if command == CMD_DISC {
            return Ok(());
        }
        if length > MAX_REQUEST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request too large",
            ));
        }
        let mut payload = vec![0; if command == CMD_WRITE { length } else { 0 }];
        stream.read_exact(&mut payload)?;
        let aligned = length != 0
            && length % BLOCK_BYTES == 0
            && offset % BLOCK_BYTES as u64 == 0
            && offset
                .checked_add(length as u64)
                .is_some_and(|end| end <= size);
        let lba = (offset / BLOCK_BYTES as u64) as usize;
        let op = match (command, flags) {
            (CMD_READ, 0) if aligned => Operation::Read {
                lba,
                blocks: length / BLOCK_BYTES,
            },
            (CMD_WRITE, 0) if aligned => Operation::Write {
                lba,
                data: payload
                    .chunks_exact(BLOCK_BYTES)
                    .map(|block| Box::new(block.try_into().expect("aligned request")))
                    .collect(),
            },
            (CMD_FLUSH, 0) if offset == 0 && length == 0 => Operation::Flush,
            _ => {
                simple_reply(stream, EINVAL, handle, &[])?;
                continue;
            }
        };
        let mut trace = Vec::new();
        let result = match device.try_submit(op, &mut trace) {
            Ok(id) => {
                let completion = device
                    .complete_next(Driver::Explicit, &mut trace)?
                    .expect("submitted request");
                debug_assert_eq!(completion.id, id);
                completion.result
            }
            Err(SubmitError::Rejected(error)) => Err(error),
            Err(SubmitError::Full(_)) => {
                return Err(io::Error::other("unexpected pending request"))
            }
        };
        for entry in trace {
            eprintln!("{entry}");
        }
        let result = result.and_then(|response| {
            if let (CMD_FLUSH, Some(path)) = (command, storage) {
                persistence::save(path, &device.checkpoint())?;
                eprintln!("Synced flash.img and its directory");
            }
            Ok(response)
        });
        match result {
            Ok(Response::Read(blocks)) => simple_reply(stream, 0, handle, &blocks)?,
            Ok(Response::Done) => simple_reply(stream, 0, handle, &[])?,
            Err(error) => {
                eprintln!("device error: {error}");
                simple_reply(stream, EIO, handle, &[])?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{put_u16, put_u32, put_u64, SIMPLE_REPLY_MAGIC};
    use std::io::Write;
    use std::time::Duration;

    fn request(
        socket: &mut UnixStream,
        command: u16,
        handle: u64,
        offset: u64,
        length: usize,
        data: &[u8],
    ) {
        put_u32(socket, REQUEST_MAGIC).unwrap();
        put_u16(socket, 0).unwrap();
        put_u16(socket, command).unwrap();
        put_u64(socket, handle).unwrap();
        put_u64(socket, offset).unwrap();
        put_u32(socket, length as u32).unwrap();
        socket.write_all(data).unwrap();
    }

    fn reply(socket: &mut UnixStream, handle: u64, errno: u32) {
        assert_eq!(get_u32(socket).unwrap(), SIMPLE_REPLY_MAGIC);
        assert_eq!(get_u32(socket).unwrap(), errno);
        assert_eq!(get_u64(socket).unwrap(), handle);
    }

    #[test]
    fn rejected_write_keeps_the_stream_aligned_and_flush_survives_a_cut() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let device = std::thread::spawn(move || {
            let mut queue = BlockQueue::new(Ftl::new(), NonZeroUsize::MIN);
            let size = (queue.logical_blocks() * BLOCK_BYTES) as u64;
            serve(&mut server, &mut queue, size, None).unwrap();
            queue
        });
        let stable = [0x53; BLOCK_BYTES];
        let unflushed = [0x55; BLOCK_BYTES];
        request(&mut client, CMD_WRITE, 1, 1, BLOCK_BYTES, &unflushed);
        reply(&mut client, 1, EINVAL);
        request(&mut client, CMD_WRITE, 2, 0, BLOCK_BYTES, &stable);
        reply(&mut client, 2, 0);
        request(&mut client, CMD_FLUSH, 3, 0, 0, &[]);
        reply(&mut client, 3, 0);
        request(&mut client, CMD_WRITE, 4, 0, BLOCK_BYTES, &unflushed);
        reply(&mut client, 4, 0);
        request(&mut client, CMD_READ, 5, 0, BLOCK_BYTES, &[]);
        reply(&mut client, 5, 0);
        let mut observed = [0; BLOCK_BYTES];
        client.read_exact(&mut observed).unwrap();
        assert_eq!(observed, unflushed);
        request(&mut client, CMD_DISC, 6, 0, 0, &[]);

        let image = device.join().unwrap().power_cut();
        let mut trace = Vec::new();
        let ftl = Ftl::open(image, &mut trace).unwrap();
        let mut recovered = BlockQueue::new(ftl, NonZeroUsize::MIN);
        assert_eq!(*recovered.read(0, &mut trace).unwrap(), stable);
    }
}
