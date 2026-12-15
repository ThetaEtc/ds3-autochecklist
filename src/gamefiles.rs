use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use aes::cipher::{block_padding::NoPadding, BlockDecrypt, BlockDecryptMut, KeyInit, KeyIvInit};
use num_bigint::BigUint;

use crate::tr;

const KEYS: &str = include_str!("../data/archive_keys.txt");
const ARCHIVES: [&str; 7] = ["Data1", "Data2", "Data3", "Data4", "Data5", "DLC1", "DLC2"];
const REGULATION_KEY: &[u8; 32] = b"ds3#jn/8_7(rsY9pg55GFN7VFL#+3n/)";
const ICON_SIZE: usize = 128;
// Sanity limits against damaged or modded game files.
const MAX_TEXTURE_SIDE: usize = 8192;
const MAX_FILE_SIZE: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
pub enum GameError {
    Params,
    ParamsFormat,
    NoRingParams,
    NoGoodsParams,
    NoArchives,
}

impl std::fmt::Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            GameError::Params => tr(
                "the game params (Data0.bdt) could not be read",
                "не удалось прочитать параметры игры (Data0.bdt)",
            ),
            GameError::ParamsFormat => tr("unexpected Data0.bdt format", "неожиданный формат Data0.bdt"),
            GameError::NoRingParams => tr("ring params not found in Data0.bdt", "в Data0.bdt нет параметров колец"),
            GameError::NoGoodsParams => {
                tr("item params not found in Data0.bdt", "в Data0.bdt нет параметров предметов")
            }
            GameError::NoArchives => tr(
                "the game archives (Data1.bhd and others) could not be read",
                "не удалось прочитать архивы игры (Data1.bhd и другие)",
            ),
        })
    }
}

#[derive(Default, Clone)]
pub struct GameItem {
    pub icon: Option<String>,
    pub name_en: Option<String>,
    pub name_ru: Option<String>,
    pub info_en: Option<String>,
    pub info_ru: Option<String>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}
fn utf16_at(b: &[u8], o: usize) -> Option<String> {
    let mut v = Vec::new();
    let mut i = o;
    loop {
        let c = u16_at(b, i)?;
        if c == 0 {
            break;
        }
        v.push(c);
        i += 2;
    }
    Some(String::from_utf16_lossy(&v))
}

fn steam_libraries(steam: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam.to_path_buf()];
    if let Ok(t) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        for line in t.lines() {
            let parts: Vec<&str> = line.split('"').collect();
            if parts.len() >= 4 && parts[1] == "path" {
                libs.push(PathBuf::from(parts[3].replace("\\\\", "\\")));
            }
        }
    }
    libs
}

pub fn find_game_dir(steam: &Path) -> Option<PathBuf> {
    steam_libraries(steam)
        .into_iter()
        .map(|l| l.join("steamapps").join("common").join("DARK SOULS III").join("Game"))
        .find(|g| g.join("Data1.bhd").is_file() && g.join("Data0.bdt").is_file())
}

// AES key and the encrypted byte ranges of an archive entry
type EntryAes = ([u8; 16], Vec<(u64, u64)>);

struct Entry {
    padded: u64,
    offset: u64,
    size: u64,
    aes: Option<EntryAes>,
}

struct Archives {
    dir: PathBuf,
    files: HashMap<u32, (usize, Entry)>,
}

fn path_hash(p: &str) -> u32 {
    p.to_ascii_lowercase()
        .replace('\\', "/")
        .bytes()
        .fold(0u32, |h, c| h.wrapping_mul(37).wrapping_add(c as u32))
}

fn rsa_decrypt(data: &[u8], n: &BigUint, e: &BigUint) -> Vec<u8> {
    let k = n.bits().div_ceil(8) as usize;
    let mut out = Vec::with_capacity(data.len());
    for block in data.chunks(k) {
        let m = BigUint::from_bytes_be(block).modpow(e, n).to_bytes_be();
        out.resize(out.len() + (k - 1).saturating_sub(m.len()), 0);
        out.extend_from_slice(&m);
    }
    out
}

fn parse_bhd(b: &[u8], archive: usize, files: &mut HashMap<u32, (usize, Entry)>) -> Option<()> {
    if b.get(0..4)? != b"BHD5" {
        return None;
    }
    let buckets = u32_at(b, 0x10)? as usize;
    let bucket_table = u32_at(b, 0x14)? as usize;
    for i in 0..buckets {
        let count = u32_at(b, bucket_table + i * 8)? as usize;
        let start = u32_at(b, bucket_table + i * 8 + 4)? as usize;
        for j in 0..count {
            let o = start + j * 0x28;
            let aes_off = u64_at(b, o + 0x18)? as usize;
            let aes = if aes_off == 0 {
                None
            } else {
                let key: [u8; 16] = b.get(aes_off..aes_off + 16)?.try_into().ok()?;
                let n = u32_at(b, aes_off + 16)? as usize;
                let mut ranges = Vec::with_capacity(n);
                for r in 0..n {
                    let p = aes_off + 20 + r * 16;
                    let (s, e) = (u64_at(b, p)? as i64, u64_at(b, p + 8)? as i64);
                    if s >= 0 && e > s {
                        ranges.push((s as u64, e as u64));
                    }
                }
                Some((key, ranges))
            };
            let entry = Entry {
                padded: u32_at(b, o + 4)? as u64,
                offset: u64_at(b, o + 8)?,
                size: u64_at(b, o + 0x20)?,
                aes,
            };
            files.insert(u32_at(b, o)?, (archive, entry));
        }
    }
    Some(())
}

impl Archives {
    fn open(dir: &Path) -> Result<Self, GameError> {
        let mut files = HashMap::new();
        for line in KEYS.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            let mut it = line.split('\t');
            let (Some(name), Some(e), Some(n)) = (it.next(), it.next(), it.next()) else {
                continue;
            };
            let Some(idx) = ARCHIVES.iter().position(|a| *a == name) else {
                continue;
            };
            let bhd = dir.join(format!("{name}.bhd"));
            let Ok(raw) = fs::read(&bhd) else {
                continue;
            };
            let (Some(n), Some(e)) =
                (BigUint::parse_bytes(n.as_bytes(), 16), BigUint::parse_bytes(e.as_bytes(), 10))
            else {
                continue;
            };
            // A damaged or modded archive is skipped; the others may still have what we need.
            if parse_bhd(&rsa_decrypt(&raw, &n, &e), idx, &mut files).is_none() {
                crate::log::write(&format!("{} could not be read, skipped", bhd.display()));
            }
        }
        if files.is_empty() {
            return Err(GameError::NoArchives);
        }
        Ok(Archives { dir: dir.to_path_buf(), files })
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let (archive, e) = self.files.get(&path_hash(path))?;
        if e.padded > MAX_FILE_SIZE {
            return None;
        }
        let mut f = File::open(self.dir.join(format!("{}.bdt", ARCHIVES[*archive]))).ok()?;
        f.seek(SeekFrom::Start(e.offset)).ok()?;
        let mut buf = vec![0u8; e.padded as usize];
        f.read_exact(&mut buf).ok()?;
        if let Some((key, ranges)) = &e.aes {
            let c = aes::Aes128::new(key.into());
            for &(s, t) in ranges {
                for block in buf.get_mut(s as usize..t as usize)?.as_chunks_mut::<16>().0 {
                    c.decrypt_block(block.into());
                }
            }
        }
        if e.size != 0 && (e.size as usize) < buf.len() {
            buf.truncate(e.size as usize);
        }
        Some(buf)
    }
}

fn dcx(b: &[u8]) -> Option<Vec<u8>> {
    if b.get(0..4)? != b"DCX\0" || b.get(0x28..0x2C)? != b"DFLT" {
        return None;
    }
    let be = |o: usize| Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    let (raw_size, packed) = (be(0x1C)?, be(0x20)?);
    let out = miniz_oxide::inflate::decompress_to_vec_zlib(b.get(0x4C..0x4C + packed)?).ok()?;
    (out.len() == raw_size).then_some(out)
}

fn bnd4(b: &[u8]) -> Option<Vec<(String, &[u8])>> {
    if b.get(0..4)? != b"BND4" {
        return None;
    }
    let count = u32_at(b, 0x0C)? as usize;
    let esize = u64_at(b, 0x20)? as usize;
    let unicode = *b.get(0x30)? == 1;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = 0x40 + i * esize;
        let size = u64_at(b, o + 8)? as usize;
        let data_off = u32_at(b, o + if esize >= 0x20 { 24 } else { 16 })? as usize;
        let name_off = u32_at(b, o + esize - 4)? as usize;
        let name = if unicode { utf16_at(b, name_off)? } else { String::new() };
        out.push((name, b.get(data_off..data_off + size)?));
    }
    Some(out)
}

fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn param(b: &[u8]) -> Option<HashMap<u32, &[u8]>> {
    let rows = u16_at(b, 0x0A)? as usize;
    let offs: Vec<(u32, usize)> = (0..rows)
        .map(|i| Some((u32_at(b, 0x40 + i * 24)?, u64_at(b, 0x40 + i * 24 + 8)? as usize)))
        .collect::<Option<_>>()?;
    let size = match offs.as_slice() {
        [a, b2, ..] => b2.1.checked_sub(a.1)?,
        _ => return Some(HashMap::new()),
    };
    offs.into_iter().map(|(id, o)| Some((id, b.get(o..o + size)?))).collect()
}

fn fmg(b: &[u8], out: &mut HashMap<u32, String>) -> Option<()> {
    let groups = u32_at(b, 0x0C)? as usize;
    let strings_at = u64_at(b, 0x18)? as usize;
    for g in 0..groups {
        let o = 0x28 + g * 16;
        let (index, first, last) = (u32_at(b, o)? as usize, u32_at(b, o + 4)?, u32_at(b, o + 8)?);
        for (k, id) in (first..=last).enumerate() {
            let s = u64_at(b, strings_at + (index + k) * 8)? as usize;
            if s != 0 {
                let t = utf16_at(b, s)?;
                if !t.trim().is_empty() {
                    out.insert(id, t);
                }
            }
        }
    }
    Some(())
}

fn tpf_texture<'a>(b: &'a [u8], name: Option<&str>) -> Option<&'a [u8]> {
    if b.get(0..4)? != b"TPF\0" {
        return None;
    }
    let count = u32_at(b, 8)? as usize;
    let utf16 = *b.get(0x0E)? == 1;
    for i in 0..count {
        let e = 0x10 + i * 0x14;
        let (off, size) = (u32_at(b, e)? as usize, u32_at(b, e + 4)? as usize);
        let matches = match name {
            None => true,
            Some(want) => {
                let at = u32_at(b, e + 12)? as usize;
                let got = if utf16 {
                    utf16_at(b, at)?
                } else {
                    let end = at + b.get(at..)?.iter().position(|&c| c == 0)?;
                    String::from_utf8_lossy(&b[at..end]).into_owned()
                };
                got == want
            }
        };
        if matches {
            return b.get(off..off + size);
        }
    }
    None
}

fn dds_rgba(dds: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    if dds.get(0..4)? != b"DDS " {
        return None;
    }
    let (h, w) = (u32_at(dds, 12)? as usize, u32_at(dds, 16)? as usize);
    if w == 0 || h == 0 || w > MAX_TEXTURE_SIDE || h > MAX_TEXTURE_SIDE {
        return None;
    }
    let four = dds.get(84..88)?;
    let (format, data) = if four == b"DX10" {
        (u32_at(dds, 128)?, dds.get(148..)?)
    } else {
        let f = match four {
            b"DXT1" => 71,
            b"DXT5" => 77,
            _ => return None,
        };
        (f, dds.get(128..)?)
    };
    let block = match format {
        70..=72 => 8,
        76..=78 => 16,
        97..=99 => 16,
        _ => return None,
    };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if data.len() < bw * bh * block {
        return None;
    }
    let mut rgba = vec![0u8; w * h * 4];
    let mut tmp = [0u8; 64];
    for by in 0..bh {
        for bx in 0..bw {
            let src = &data[(by * bw + bx) * block..][..block];
            match block {
                8 => bcdec_rs::bc1(src, &mut tmp, 16),
                _ if format >= 97 => bcdec_rs::bc7(src, &mut tmp, 16),
                _ => bcdec_rs::bc3(src, &mut tmp, 16),
            }
            for y in 0..4 {
                let (py, px) = (by * 4 + y, bx * 4);
                if py >= h {
                    continue;
                }
                let n = 4.min(w - px) * 4;
                rgba[(py * w + px) * 4..][..n].copy_from_slice(&tmp[y * 16..][..n]);
            }
        }
    }
    Some((w, h, rgba))
}

fn downscale(w: usize, h: usize, src: &[u8], size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let (x0, x1) = (x * w / size, ((x + 1) * w / size).max(x * w / size + 1));
            let (y0, y1) = (y * h / size, ((y + 1) * h / size).max(y * h / size + 1));
            let mut acc = [0u64; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &src[(sy * w + sx) * 4..][..4];
                    let a = p[3] as u64;
                    acc[0] += p[0] as u64 * a;
                    acc[1] += p[1] as u64 * a;
                    acc[2] += p[2] as u64 * a;
                    acc[3] += a;
                }
            }
            let n = ((x1 - x0) * (y1 - y0)) as u64;
            let d = &mut out[(y * size + x) * 4..][..4];
            for c in 0..3 {
                d[c] = acc[c].checked_div(acc[3]).unwrap_or(0) as u8;
            }
            d[3] = (acc[3] / n) as u8;
        }
    }
    out
}

fn crop(w: usize, src: &[u8], x0: usize, y0: usize, cw: usize, ch: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(cw * ch * 4);
    for y in y0..y0 + ch {
        out.extend_from_slice(src.get((y * w + x0) * 4..(y * w + x0 + cw) * 4)?);
    }
    Some(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn png(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 4 + 1));
    for row in rgba.chunks(w * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 8));
    chunk(b"IEND", &[]);
    out
}

fn regulation(game: &Path) -> Option<Vec<u8>> {
    let b = fs::read(game.join("Data0.bdt")).ok()?;
    let mut data = b.get(16..)?.to_vec();
    let n = data.len() / 16 * 16;
    cbc::Decryptor::<aes::Aes256>::new(REGULATION_KEY.into(), b[..16].into())
        .decrypt_padded_mut::<NoPadding>(&mut data[..n])
        .ok()?;
    dcx(&data)
}

fn texts(arc: &Archives, lang: &str, packs: &[&str], kinds: &[&str]) -> HashMap<String, HashMap<u32, String>> {
    let mut out: HashMap<String, HashMap<u32, String>> = HashMap::new();
    for pack in packs {
        let Some(b) = arc.read(&format!("/msg/{lang}/{pack}.msgbnd.dcx")).and_then(|b| dcx(&b)) else {
            continue;
        };
        for (name, data) in bnd4(&b).unwrap_or_default() {
            let file = base_name(&name);
            let stem = file.trim_end_matches(".fmg");
            let kind = stem.strip_suffix("_dlc1").or_else(|| stem.strip_suffix("_dlc2")).unwrap_or(stem);
            if kinds.contains(&kind) {
                fmg(data, out.entry(kind.to_string()).or_default());
            }
        }
    }
    out
}

// (menu text id, icon) by gesture number in the save, from the table in DarkSoulsIII.exe
const GESTURES: [(u32, usize); 33] = [
    (301002, 5), (301009, 2), (301010, 3), (301007, 11), (301001, 0), (301125, 34),
    (301132, 6), (301129, 38), (301127, 36), (301005, 14), (301133, 13), (301118, 16),
    (301003, 12), (301008, 1), (301117, 15), (301004, 10), (301014, 8), (301121, 29),
    (301016, 4), (301131, 40), (301134, 41), (301120, 24), (301015, 9), (301139, 44),
    (301119, 18), (301126, 35), (301128, 37), (301013, 7), (301138, 43), (301137, 42),
    (301123, 32), (301124, 33), (301130, 39),
];

fn gestures(arc: &Archives, icon_dir: &Path) -> (HashMap<usize, GameItem>, bool) {
    let packs = ["menu", "menu_dlc1", "menu_dlc2"];
    let kinds = ["FDP_メニューテキスト"];
    let en = texts(arc, "engus", &packs, &kinds);
    let ru = texts(arc, "rusru", &packs, &kinds);
    let name = |t: &HashMap<String, HashMap<u32, String>>, id: u32| t.get(kinds[0]).and_then(|m| m.get(&id)).cloned();

    let file = |icon: usize| format!("gesture_{icon:02}.png");
    let paper = icon_dir.join("paper.png");
    let light = icon_dir.join("paper_light.png");
    let missing = !paper.is_file() || !light.is_file() || GESTURES.iter().any(|&(_, icon)| !icon_dir.join(file(icon)).is_file());
    let tpf = missing.then(|| arc.read("/menu/01_common.tpf.dcx")).flatten().and_then(|b| dcx(&b));
    let texture = |name| tpf.as_ref().and_then(|t| dds_rgba(tpf_texture(t, Some(name))?));
    let atlas = texture("MENU_Icon_07000");
    let sheet = (!paper.is_file() || !light.is_file()).then(|| texture("MENU_Gesture3")).flatten();
    let have_paper = paper.is_file()
        || sheet.as_ref().is_some_and(|(w, _, rgba)| {
            let (pw, ph) = (472, 590);
            crop(*w, rgba, 0, 0, pw, ph).is_some_and(|c| fs::write(&paper, png(pw, ph, &c)).is_ok())
        });
    let have_light = light.is_file()
        || sheet.as_ref().is_some_and(|(w, _, rgba)| {
            let (pw, ph) = (440, 590);
            crop(*w, rgba, 0, 0, pw, ph).is_some_and(|mut c| {
                for px in c.as_chunks_mut::<4>().0 {
                    let lum = (px[0] as f32 * 0.3 + px[1] as f32 * 0.59 + px[2] as f32 * 0.11) * 1.7;
                    let v = (250.0 - lum).clamp(0.0, 255.0);
                    px[0] = v as u8;
                    px[1] = (v * 0.94) as u8;
                    px[2] = (v * 0.82) as u8;
                }
                fs::write(&light, png(pw, ph, &c)).is_ok()
            })
        });
    let cell = 160;
    let mut out = HashMap::new();
    for (i, &(text, icon)) in GESTURES.iter().enumerate() {
        let path = icon_dir.join(file(icon));
        let have = path.is_file()
            || atlas.as_ref().is_some_and(|(w, _, rgba)| {
                crop(*w, rgba, icon % 12 * cell, icon / 12 * cell, cell, cell)
                    .is_some_and(|c| fs::write(&path, png(ICON_SIZE, ICON_SIZE, &downscale(cell, cell, &c, ICON_SIZE))).is_ok())
            });
        out.insert(
            i,
            GameItem {
                icon: have.then(|| file(icon)),
                name_en: name(&en, text),
                name_ru: name(&ru, text),
                ..Default::default()
            },
        );
    }
    (out, have_paper && have_light)
}

// The title logo from the title screen, without the edition line under it,
// its black background turned into transparency.
fn title_logo(arc: &Archives, icon_dir: &Path) -> bool {
    let path = icon_dir.join("logo.png");
    if path.is_file() {
        return true;
    }
    let Some((w, h, rgba)) = arc
        .read("/menu/02_title.tpf.dcx")
        .and_then(|b| dcx(&b))
        .and_then(|t| dds_rgba(tpf_texture(&t, Some("MENU_DS3_LOGO"))?))
    else {
        return false;
    };
    let lit = |x: usize, y: usize| rgba[(y * w + x) * 4..][..3].iter().any(|&c| c > 40);
    let row_lit = |y: usize| (0..w).any(|x| lit(x, y));
    // the first band of lit rows taller than 64px is the title; the edition line comes below it
    let (mut y, mut band) = (0, None);
    while y < h && band.is_none() {
        let start = y;
        while y < h && row_lit(y) {
            y += 1;
        }
        if y - start > 64 {
            band = Some((start, y));
        }
        y += 1;
    }
    let Some((top, bottom)) = band else { return false };
    let cols: Vec<usize> = (0..w).filter(|&x| (top..bottom).any(|y| lit(x, y))).collect();
    let (Some(&left), Some(&last)) = (cols.first(), cols.last()) else { return false };
    let (cw, ch) = (last + 1 - left, bottom - top);
    let Some(mut c) = crop(w, &rgba, left, top, cw, ch) else { return false };
    for px in c.as_chunks_mut::<4>().0 {
        let a = px[0].max(px[1]).max(px[2]);
        for v in &mut px[..3] {
            *v = if a == 0 { 0 } else { (*v as u32 * 255 / a as u32) as u8 };
        }
        px[3] = a;
    }
    fs::write(&path, png(cw, ch, &c)).is_ok()
}

pub struct GameData {
    pub items: HashMap<u32, GameItem>,
    pub gestures: HashMap<usize, GameItem>,
    pub paper: bool,
    pub logo: bool,
}

pub fn load(game: &Path, ids: &[u32], icon_dir: &Path) -> Result<GameData, GameError> {
    let reg = regulation(game).ok_or(GameError::Params)?;
    let bundle = bnd4(&reg).ok_or(GameError::ParamsFormat)?;
    let table = |name: &str| {
        bundle
            .iter()
            .find(|(n, _)| base_name(n).eq_ignore_ascii_case(name))
            .and_then(|(_, d)| param(d))
    };
    let rings = table("EquipParamAccessory.param").ok_or(GameError::NoRingParams)?;
    let goods = table("EquipParamGoods.param").ok_or(GameError::NoGoodsParams)?;

    let arc = Archives::open(game)?;
    // アクセサリ rings, アイテム goods, 名 name, 説明 description
    let packs = ["item", "item_dlc1", "item_dlc2"];
    let kinds = ["アクセサリ名", "アクセサリ説明", "アイテム名", "アイテム説明"];
    let en = texts(&arc, "engus", &packs, &kinds);
    let ru = texts(&arc, "rusru", &packs, &kinds);
    let text = |t: &HashMap<String, HashMap<u32, String>>, k: &str, id: u32| {
        t.get(k).and_then(|m| m.get(&id)).map(|s| s.replace("\r\n", "\n").trim().to_string())
    };

    if let Err(e) = fs::create_dir_all(icon_dir) {
        crate::log::write(&format!("cannot create {}: {e}", icon_dir.display()));
    }
    let (gestures, paper) = gestures(&arc, icon_dir);
    let logo = title_logo(&arc, icon_dir);
    let mut done: HashSet<u16> = HashSet::new();
    let mut out = HashMap::new();
    for &id in ids {
        let row = id & 0x0FFF_FFFF;
        let (row_bytes, icon_off, prefix) = match id >> 28 {
            2 => (rings.get(&row), 34, "アクセサリ"),
            4 => (goods.get(&row), 44, "アイテム"),
            _ => continue,
        };
        let Some(r) = row_bytes else { continue };
        let mut item = GameItem {
            name_en: text(&en, &format!("{prefix}名"), row),
            name_ru: text(&ru, &format!("{prefix}名"), row),
            info_en: text(&en, &format!("{prefix}説明"), row),
            info_ru: text(&ru, &format!("{prefix}説明"), row),
            icon: None,
        };
        if let Some(icon) = u16_at(r, icon_off) {
            let file = format!("{icon:05}.png");
            let path = icon_dir.join(&file);
            if path.is_file() || done.contains(&icon) {
                item.icon = Some(file);
            } else if let Some((w, h, rgba)) = arc
                .read(&format!("/menu/knowledge/menu_knowledge_{icon:05}.tpf.dcx"))
                .and_then(|b| dcx(&b))
                .and_then(|t| dds_rgba(tpf_texture(&t, None)?))
            {
                let small = downscale(w, h, &rgba, ICON_SIZE);
                if fs::write(&path, png(ICON_SIZE, ICON_SIZE, &small)).is_ok() {
                    done.insert(icon);
                    item.icon = Some(file);
                }
            }
        }
        out.insert(id, item);
    }
    Ok(GameData { items: out, gestures, paper, logo })
}
