use io_journey::nand::BLOCK_BYTES;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;

pub(crate) const NBD_MAGIC: u64 = 0x4e42444d41474943;
pub(crate) const IHAVEOPT: u64 = 0x49484156454f5054;
pub(crate) const OPTION_REPLY_MAGIC: u64 = 0x0003e889045565a9;
pub(crate) const REQUEST_MAGIC: u32 = 0x25609513;
pub(crate) const SIMPLE_REPLY_MAGIC: u32 = 0x67446698;

pub(crate) const FLAG_FIXED_NEWSTYLE: u16 = 1;
pub(crate) const FLAG_NO_ZEROES: u16 = 2;
pub(crate) const CLIENT_FIXED_NEWSTYLE: u32 = 1;
pub(crate) const CLIENT_NO_ZEROES: u32 = 2;

pub(crate) const OPT_ABORT: u32 = 2;
pub(crate) const OPT_LIST: u32 = 3;
pub(crate) const OPT_INFO: u32 = 6;
pub(crate) const OPT_GO: u32 = 7;
pub(crate) const REP_ACK: u32 = 1;
pub(crate) const REP_SERVER: u32 = 2;
pub(crate) const REP_INFO: u32 = 3;
pub(crate) const REP_ERR_UNSUP: u32 = 0x8000_0001;

pub(crate) const INFO_EXPORT: u16 = 0;
pub(crate) const INFO_BLOCK_SIZE: u16 = 3;

pub(crate) const TRANSMISSION_HAS_FLAGS: u16 = 1;
pub(crate) const TRANSMISSION_SEND_FLUSH: u16 = 1 << 2;
pub(crate) const TRANSMISSION_FLAGS: u16 = TRANSMISSION_HAS_FLAGS | TRANSMISSION_SEND_FLUSH;

pub(crate) const CMD_READ: u16 = 0;
pub(crate) const CMD_WRITE: u16 = 1;
pub(crate) const CMD_DISC: u16 = 2;
pub(crate) const CMD_FLUSH: u16 = 3;

pub(crate) const EINVAL: u32 = 22;
pub(crate) const MAX_REQUEST: usize = 1024 * 1024;
const REP_ERR_UNKNOWN: u32 = 0x8000_0006;
const REP_ERR_BLOCK_SIZE_REQD: u32 = 0x8000_0008;

pub(crate) fn negotiate(stream: &mut UnixStream, export_bytes: u64) -> io::Result<bool> {
    put_u64(stream, NBD_MAGIC)?;
    put_u64(stream, IHAVEOPT)?;
    put_u16(stream, FLAG_FIXED_NEWSTYLE | FLAG_NO_ZEROES)?;
    stream.flush()?;
    let client_flags = get_u32(stream)?;
    let known = CLIENT_FIXED_NEWSTYLE | CLIENT_NO_ZEROES;
    if client_flags & !known != 0 || client_flags & CLIENT_FIXED_NEWSTYLE == 0 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "unsupported client flags",
        ));
    }
    loop {
        if get_u64(stream)? != IHAVEOPT {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "invalid option magic",
            ));
        }
        let option = get_u32(stream)?;
        let length = get_u32(stream)? as usize;
        if length > 1024 * 1024 {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "option payload too large",
            ));
        }
        let mut payload = vec![0_u8; length];
        stream.read_exact(&mut payload)?;
        match option {
            OPT_ABORT => {
                option_reply(stream, option, REP_ACK, &[])?;
                return Ok(false);
            }
            OPT_LIST => {
                let mut item = Vec::new();
                item.extend_from_slice(&0_u32.to_be_bytes());
                option_reply(stream, option, REP_SERVER, &item)?;
                option_reply(stream, option, REP_ACK, &[])?;
            }
            OPT_INFO | OPT_GO => {
                let (name, requested) = parse_info_requests(&payload)?;
                if !name.is_empty() {
                    option_reply(stream, option, REP_ERR_UNKNOWN, &[])?;
                    continue;
                }
                if option == OPT_GO && !requested.contains(&INFO_BLOCK_SIZE) {
                    option_reply(stream, option, REP_ERR_BLOCK_SIZE_REQD, &[])?;
                    continue;
                }
                let mut export = Vec::with_capacity(12);
                export.extend_from_slice(&INFO_EXPORT.to_be_bytes());
                export.extend_from_slice(&export_bytes.to_be_bytes());
                export.extend_from_slice(&TRANSMISSION_FLAGS.to_be_bytes());
                option_reply(stream, option, REP_INFO, &export)?;
                if requested.contains(&INFO_BLOCK_SIZE) {
                    let mut block = Vec::with_capacity(14);
                    block.extend_from_slice(&INFO_BLOCK_SIZE.to_be_bytes());
                    block.extend_from_slice(&(BLOCK_BYTES as u32).to_be_bytes());
                    block.extend_from_slice(&(BLOCK_BYTES as u32).to_be_bytes());
                    block.extend_from_slice(&(MAX_REQUEST as u32).to_be_bytes());
                    option_reply(stream, option, REP_INFO, &block)?;
                }
                option_reply(stream, option, REP_ACK, &[])?;
                if option == OPT_GO {
                    return Ok(true);
                }
            }
            _ => option_reply(stream, option, REP_ERR_UNSUP, &[])?,
        }
    }
}

fn parse_info_requests(payload: &[u8]) -> io::Result<(&[u8], Vec<u16>)> {
    if payload.len() < 6 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "short INFO/GO payload",
        ));
    }
    let name_len = u32::from_be_bytes(payload[0..4].try_into().unwrap()) as usize;
    if name_len > payload.len() - 6 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid export name length",
        ));
    }
    let count_at = 4 + name_len;
    let count = u16::from_be_bytes(payload[count_at..count_at + 2].try_into().unwrap()) as usize;
    let list = &payload[count_at + 2..];
    if list.len() != count * 2 {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid INFO request count",
        ));
    }
    Ok((
        &payload[4..count_at],
        list.chunks_exact(2)
            .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
            .collect(),
    ))
}

pub(crate) fn option_reply(
    stream: &mut UnixStream,
    option: u32,
    reply: u32,
    payload: &[u8],
) -> io::Result<()> {
    put_u64(stream, OPTION_REPLY_MAGIC)?;
    put_u32(stream, option)?;
    put_u32(stream, reply)?;
    put_u32(stream, payload.len() as u32)?;
    stream.write_all(payload)?;
    stream.flush()
}

pub(crate) fn simple_reply(
    stream: &mut UnixStream,
    error: u32,
    handle: [u8; 8],
    payload: &[io_journey::nand::Block],
) -> io::Result<()> {
    put_u32(stream, SIMPLE_REPLY_MAGIC)?;
    put_u32(stream, error)?;
    stream.write_all(&handle)?;
    if error == 0 {
        for block in payload {
            stream.write_all(block.as_ref())?;
        }
    }
    stream.flush()
}

pub(crate) fn put_u16(writer: &mut impl Write, value: u16) -> io::Result<()> {
    writer.write_all(&value.to_be_bytes())
}

pub(crate) fn put_u32(writer: &mut impl Write, value: u32) -> io::Result<()> {
    writer.write_all(&value.to_be_bytes())
}

pub(crate) fn put_u64(writer: &mut impl Write, value: u64) -> io::Result<()> {
    writer.write_all(&value.to_be_bytes())
}

pub(crate) fn get_u16(reader: &mut impl Read) -> io::Result<u16> {
    let mut bytes = [0_u8; 2];
    reader.read_exact(&mut bytes)?;
    Ok(u16::from_be_bytes(bytes))
}

pub(crate) fn get_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0_u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

pub(crate) fn get_u64(reader: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0_u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_be_bytes(bytes))
}
