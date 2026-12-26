//! Shortened sounds (26 §4): our Ogg Vorbis files without their opening.
//!
//! Every Ogg Vorbis file opens with a few KB of headers (the decoder's codebooks), and for one
//! encoder and quality they are always the same, but for the stream's serial number and the
//! pages' checksums. In our short sounds that is a third of all the bytes. Packaging the game
//! (`mftr-tools sfx shorten`) leaves them out: `<name>.ogg` becomes `<name>.oggshort`, and
//! [`restore`] gives back the original file, byte for byte. In the repository every sound stays an
//! ordinary `.ogg` that any program opens.
//!
//! The file: [`MAGIC`], the opening's id (8 bytes, little-endian), then the original from the end
//! of its opening. The openings we know are compiled in (`openings/`, written by `mftr-tools sfx
//! openings`). A shortened file is as untrusted as the rest of a pack: what isn't one of these is
//! an error, and it can only grow by the size of an opening.

pub const EXTENSION: &str = "oggshort";
pub const MAGIC: &[u8; 8] = b"MFTRogg1";
const HEAD: usize = MAGIC.len() + 8;

/// The openings of the files `mftr-tools sfx build` writes, serial numbers and checksums zeroed.
const OPENINGS: &[&[u8]] = &[
    include_bytes!("openings/mono.bin"),
    include_bytes!("openings/stereo.bin"),
    include_bytes!("openings/mono_loop.bin"),
    include_bytes!("openings/stereo_loop.bin"),
];

/// An opening's name in a shortened file: FNV-1a 64 of its bytes.
fn id(opening: &[u8]) -> u64 {
    opening.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// The length of the Ogg page at the start of `b`, if a whole one is there.
fn page_len(b: &[u8]) -> Option<usize> {
    if !b.starts_with(b"OggS") {
        return None;
    }
    let lacing = b.get(27..27 + usize::from(*b.get(26)?))?;
    let len = 27 + lacing.len() + lacing.iter().map(|l| usize::from(*l)).sum::<usize>();
    (len <= b.len()).then_some(len)
}

/// Ogg's page checksum: CRC-32 with polynomial 0x04c11db7, unreflected, starting from 0.
fn crc(page: &[u8]) -> u32 {
    page.iter().fold(0u32, |mut c, b| {
        c ^= u32::from(*b) << 24;
        for _ in 0..8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04c1_1db7 } else { c << 1 };
        }
        c
    })
}

/// Gives every page of an opening this serial number, and its checksum (or zero for both).
fn stamp(opening: &mut [u8], serial: Option<[u8; 4]>) {
    let mut at = 0;
    while let Some(len) = page_len(&opening[at..]) {
        let page = &mut opening[at..at + len];
        page[14..18].copy_from_slice(&serial.unwrap_or_default());
        page[22..26].fill(0);
        if serial.is_some() {
            let sum = crc(page);
            page[22..26].copy_from_slice(&sum.to_le_bytes());
        }
        at += len;
    }
}

/// The opening of an Ogg Vorbis file as it is kept in `openings/`: its pages up to the first with
/// audio. `None` if it isn't one.
pub fn opening(ogg: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0;
    loop {
        let len = page_len(&ogg[at..])?;
        if ogg[at + 6..at + 14] != [0; 8] {
            break;
        }
        at += len;
    }
    let mut out = ogg[..at].to_vec();
    stamp(&mut out, None);
    (at > 0).then_some(out)
}

/// `ogg` without its opening; `None` if that's not one we know, or wouldn't come back the same.
pub fn shorten(ogg: &[u8]) -> Option<Vec<u8>> {
    let opening = opening(ogg)?;
    let known = OPENINGS.iter().find(|o| **o == opening)?;
    let mut out = Vec::with_capacity(HEAD + ogg.len() - opening.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&id(known).to_le_bytes());
    out.extend_from_slice(&ogg[opening.len()..]);
    (restore(&out).ok()? == ogg).then_some(out)
}

/// The file a shortened one was made from.
pub fn restore(short: &[u8]) -> Result<Vec<u8>, String> {
    let rest = short.strip_prefix(MAGIC).ok_or("not a shortened sound")?;
    let (name, rest) = rest.split_first_chunk::<8>().ok_or("a shortened sound cut off")?;
    let name = u64::from_le_bytes(*name);
    let opening = OPENINGS
        .iter()
        .find(|o| id(o) == name)
        .ok_or_else(|| format!("shortened with an opening this version doesn't have ({name:016x})"))?;
    page_len(rest).ok_or("a shortened sound with no audio")?;
    let mut serial = [0; 4];
    serial.copy_from_slice(&rest[14..18]);
    let mut out = Vec::with_capacity(opening.len() + rest.len());
    out.extend_from_slice(opening);
    stamp(&mut out, Some(serial));
    out.extend_from_slice(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with an opening we know and one page of nothing much after it.
    fn sample() -> Vec<u8> {
        let mut page = b"OggS\0\x04".to_vec();
        page.extend_from_slice(&512u64.to_le_bytes()); // granule position
        page.extend_from_slice(&[7, 0, 0x4d, 0x46]); // serial
        page.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 1, 3, 9, 9, 9]);
        let mut out = OPENINGS[0].to_vec();
        stamp(&mut out, Some([7, 0, 0x4d, 0x46]));
        out.extend_from_slice(&page);
        out
    }

    #[test]
    fn a_shortened_file_comes_back_the_same() {
        let ogg = sample();
        let short = shorten(&ogg).unwrap();
        assert_eq!(short.len(), ogg.len() - OPENINGS[0].len() + HEAD);
        assert!(!short.starts_with(b"OggS"));
        assert_eq!(restore(&short).unwrap(), ogg);
        // What it can't give back exactly it leaves alone: a wrong checksum, another opening.
        let mut other = ogg.clone();
        other[22] ^= 1;
        assert!(shorten(&other).is_none());
        let mut other = ogg.clone();
        other[200] ^= 1;
        assert!(shorten(&other).is_none());
        assert!(shorten(b"RIFF").is_none() && shorten(&[]).is_none());
        assert!(shorten(&ogg[..OPENINGS[0].len()]).is_none(), "no audio");
    }

    #[test]
    fn what_is_not_one_is_an_error() {
        let short = shorten(&sample()).unwrap();
        assert!(restore(&sample()).unwrap_err().contains("not a shortened"));
        let mut unknown = short.clone();
        unknown[9] ^= 1;
        assert!(restore(&unknown).unwrap_err().contains("doesn't have"));
        // Cut off anywhere, or with any byte changed: an error or a file, never a panic.
        for n in 0..short.len() {
            assert!(restore(&short[..n]).is_err(), "cut at {n}");
        }
        for i in 0..short.len() {
            let mut b = short.clone();
            b[i] = !b[i];
            if let Ok(out) = restore(&b) {
                assert!(out.len() <= b.len() + 4096);
            }
        }
    }
}
