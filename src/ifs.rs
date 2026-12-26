//! Reads images from the game's `.ifs` packages: a header, a binary XML with the list of files, and the
//! files one after the other. Only what the interface needs is supported; anything unexpected gives `None`.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

#[derive(Default)]
struct Node {
    name: String,
    parent: usize,
    attrs: Vec<(String, String)>,
    ints: Vec<i64>,
}

/// Size of each number and how many there are, for each node type of the binary XML.
fn layout(kind: u8) -> Option<(usize, usize)> {
    const SIZES: [usize; 10] = [1, 1, 2, 2, 4, 4, 8, 8, 4, 8];
    Some(match kind {
        2..=9 => (SIZES[kind as usize - 2], 1),
        12..=14 => (4, 1),
        15 => (8, 1),
        16..=45 => (SIZES[(kind as usize - 16) % 10], 2 + (kind as usize - 16) / 10),
        48 | 49 | 56 => (1, 16),
        50 | 51 => (2, 8),
        52..=55 => (1, kind as usize - 51),
        _ => return None,
    })
}

/// Node names and attributes, and the values that are whole numbers. The first node is an empty root.
fn binary_xml(b: &[u8]) -> Option<Vec<Node>> {
    const LETTERS: &[u8; 64] = b"0123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz";
    if b.first() != Some(&0xa0) || b.get(1) != Some(&0x42) {
        return None;
    }
    let end = be32(b, 4)?.checked_add(8)?;
    let mut at = 8;
    // Values of 1 and 2 bytes share 4-byte slots, each size with its own position.
    let (mut data, mut bytes, mut words) = (end + 4, 0, 0);
    let align = |n: usize| n.next_multiple_of(4);
    let mut nodes = vec![Node::default()];
    let mut cur = 0;
    while at < end {
        let kind = *b.get(at)?;
        at += 1;
        let (kind, array) = (kind & !64, kind & 64 != 0);
        match kind {
            0 => continue,
            190 => {
                cur = nodes[cur].parent;
                continue;
            }
            191 => break,
            _ => {}
        }
        // Names use 6 bits per letter.
        let len = *b.get(at)? as usize;
        let packed = b.get(at + 1..at + 1 + (len * 6).div_ceil(8))?;
        at += 1 + packed.len();
        let bit = |i: usize| (packed[i / 8] >> (7 - i % 8) & 1) as usize;
        let name: String = (0..len).map(|c| LETTERS[(0..6).fold(0, |v, i| v << 1 | bit(c * 6 + i))] as char).collect();
        if kind == 46 {
            let n = be32(b, data)?;
            let raw = b.get(data + 4..(data + 4).checked_add(n)?)?;
            data = align(data + 4 + n);
            let text = String::from_utf8_lossy(raw).trim_end_matches('\0').to_owned();
            nodes[cur].attrs.push((name, text));
            continue;
        }
        nodes.push(Node { name, parent: cur, ..Default::default() });
        cur = nodes.len() - 1;
        if kind == 1 {
            continue;
        }
        if array || matches!(kind, 10 | 11) {
            data = align((data + 4).checked_add(be32(b, data)?)?);
            continue;
        }
        let (size, count) = layout(kind)?;
        let total = size * count;
        let from = match total {
            1 | 2 => {
                let slot = if total == 1 { &mut bytes } else { &mut words };
                if *slot % 4 == 0 {
                    *slot = data;
                }
                *slot += total;
                let from = *slot - total;
                data = data.max(align(*slot));
                from
            }
            _ => {
                data = align(data + total);
                data - align(total)
            }
        };
        if size <= 4 {
            let raw = b.get(from..from + total)?;
            nodes[cur].ints = raw.chunks(size).map(|c| c.iter().fold(0, |v, b| v << 8 | *b as i64)).collect();
        }
    }
    Some(nodes)
}

/// Undoes the game's LZ77. `size` is the expected result.
fn unpack(b: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(size.min(64 << 20));
    let mut at = 0;
    'all: while out.len() < size {
        let flags = *b.get(at)?;
        at += 1;
        for i in 0..8 {
            if flags >> i & 1 == 1 {
                out.push(*b.get(at)?);
                at += 1;
                continue;
            }
            let w = u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize;
            at += 2;
            let (back, len) = (w >> 4, (w & 15) + 3);
            if back == 0 {
                break 'all;
            }
            for _ in 0..len {
                // What comes before the beginning counts as zero.
                out.push(if back > out.len() { 0 } else { out[out.len() - back] });
            }
        }
    }
    (out.len() == size).then_some(out)
}

struct Entry {
    offset: usize,
    size: usize,
    width: usize,
    height: usize,
}

/// A package whose list was read. The file is only open while something is read from it, so it never
/// gets in the way of the game or of an update.
pub struct Package {
    path: PathBuf,
    entries: HashMap<String, Entry>,
}

fn read(f: &mut File, at: usize, size: usize) -> Option<Vec<u8>> {
    if at.checked_add(size)? as u64 > f.metadata().ok()?.len() {
        return None;
    }
    let mut b = vec![0; size];
    f.seek(SeekFrom::Start(at as u64)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}

impl Package {
    pub fn open(path: &Path) -> Option<Self> {
        let mut f = File::open(path).ok()?;
        let head = read(&mut f, 0, 36)?;
        if be32(&head, 0)? != 0x6cad_8f89 {
            return None;
        }
        let version = u16::from_be_bytes([head[4], head[5]]);
        let start = if version > 1 { 36 } else { 20 };
        let base = be32(&head, 16)?;
        let nodes = binary_xml(&read(&mut f, start, base.checked_sub(start)?)?)?;
        let mut files = HashMap::new();
        for n in &nodes {
            if nodes[n.parent].name == "tex"
                && let &[offset, size, ..] = &n.ints[..]
            {
                // Names that would start with a digit get a "_" in front.
                files.insert(n.name.trim_start_matches('_'), (base + offset as usize, size as usize));
            }
        }
        let list = files.get("texturelist_Exml")?;
        let lists = binary_xml(&read(&mut f, list.0, list.1)?)?;
        let attr = |n: &Node, k: &str| n.attrs.iter().find(|a| a.0 == k).map(|a| a.1.clone());
        let mut entries = HashMap::new();
        for r in lists.iter().filter(|n| n.name == "imgrect") {
            let image = &lists[r.parent];
            let texture = &lists[image.parent];
            let list = &lists[texture.parent];
            if attr(texture, "format").as_deref() != Some("argb8888rev") || attr(list, "compress").as_deref() != Some("avslz") {
                continue;
            }
            let (Some(name), &[x0, x1, y0, y1]) = (attr(image, "name"), &r.ints[..]) else { continue };
            let hash = format!("{:x}", md5::compute(&name));
            if let Some((offset, size)) = files.get(hash.as_str()) {
                let (width, height) = ((x1 - x0) as usize / 2, (y1 - y0) as usize / 2);
                entries.insert(name, Entry { offset: *offset, size: *size, width, height });
            }
        }
        Some(Self { path: path.to_path_buf(), entries })
    }

    pub fn image(&self, name: &str) -> Option<image::RgbaImage> {
        let e = self.entries.get(name)?;
        let raw = read(&mut File::open(&self.path).ok()?, e.offset, e.size)?;
        let size = e.width.checked_mul(e.height)?.checked_mul(4)?;
        let mut px = if be32(&raw, 4)? + 8 == raw.len() {
            if be32(&raw, 0)? != size {
                return None;
            }
            unpack(&raw[8..], size)?
        } else {
            // Not compressed: the two numbers of the header are the last pixels.
            [&raw[8..], &raw[..8]].concat()
        };
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        px.truncate(size);
        image::RgbaImage::from_raw(e.width as u32, e.height as u32, px)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lz77_repeats_and_ends() {
        // "abc", then 6 bytes from 3 back, then the end mark.
        assert_eq!(unpack(&[0b0000_0111, b'a', b'b', b'c', 0x00, 0x33, 0, 0], 9).unwrap(), b"abcabcabc");
        assert_eq!(unpack(&[0, 0x00, 0x20, 0, 0], 3).unwrap(), [0, 0, 0]);
        assert!(unpack(&[0xff, 1, 2], 9).is_none());
    }

    #[test]
    fn binary_xml_mixes_value_sizes() {
        // <a><b __type="u8">7</b><c __type="2u16">1 2</c><b __type="u8">9</b></a>, letters in 6 bits
        let name = |c: u8| (c - b'a' + 38) << 2;
        let nodes = [1, 1, name(b'a'), 3, 1, name(b'b'), 254, 19, 1, name(b'c'), 254, 3, 1, name(b'b'), 254, 254, 255, 0, 0, 0];
        let mut b = vec![0xa0, 0x42, 0xa0, 0x5f, 0, 0, 0, nodes.len() as u8];
        b.extend(nodes);
        b.extend([0, 0, 0, 8, 7, 9, 0, 0, 0, 1, 0, 2]);
        let v = binary_xml(&b).unwrap();
        assert_eq!(v.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["", "a", "b", "c", "b"]);
        assert_eq!((&v[2].ints[..], &v[3].ints[..], &v[4].ints[..]), (&[7][..], &[1, 2][..], &[9][..]));
        assert!(binary_xml(&b[..20]).is_none());
        assert!(Package::open(Path::new("Cargo.toml")).is_none());
    }
}
