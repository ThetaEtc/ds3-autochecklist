// DS30000.sl2: BND4 with USER_DATA000..011 (000-009 characters, 010 menu).
// Each entry: MD5 of the rest, IV, AES-128-CBC data.
// Slot layout follows github.com/alfizari/Dark-Souls-3-Save-Editor-PS4-PC (MIT).

use aes::cipher::{block_padding::NoPadding, BlockDecryptMut, KeyIvInit};
use md5::{Digest, Md5};

use crate::tr;

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

const DS3_KEY: [u8; 16] = [
    0xFD, 0x46, 0x4D, 0x69, 0x5E, 0x69, 0xA3, 0x9A, 0x10, 0xE3, 0x19, 0xA7, 0xAC, 0xE8, 0xB7, 0xFA,
];

pub const SLOT_COUNT: usize = 10;
pub const GESTURE_COUNT: usize = 41;

// Messages are written only when displayed, so the page can get them in both languages.
#[derive(Debug)]
pub enum SaveError {
    NotDs3Save,
    BadHeader,
    // entry name: wrong size or cannot be decrypted
    BadEntry(String),
    ChecksumMismatch(String),
    NoSlots,
    NoReadableSlot(Vec<SlotProblem>),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let damaged = tr("the save looks damaged", "сохранение выглядит повреждённым");
        match self {
            SaveError::NotDs3Save => f.write_str(tr(
                "this file is not a Dark Souls III save",
                "этот файл не является сохранением Dark Souls III",
            )),
            SaveError::BadHeader => write!(f, "{damaged} ({})", tr("archive header", "заголовок архива")),
            SaveError::BadEntry(entry) => {
                write!(f, "{damaged} ({entry} {})", tr("cannot be read", "не читается"))
            }
            SaveError::NoSlots => write!(f, "{damaged} ({})", tr("no character slots", "нет слотов персонажей")),
            SaveError::NoReadableSlot(problems) => {
                for (i, p) in problems.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "{p}")?;
                }
                Ok(())
            }
            SaveError::ChecksumMismatch(entry) => write!(
                f,
                "{} {entry}: {}",
                tr("checksum mismatch in", "не совпадает контрольная сумма в"),
                tr(
                    "the game may be writing the save right now, try again in a few seconds",
                    "возможно, игра сейчас записывает сохранение, попробуйте ещё раз через несколько секунд",
                ),
            ),
        }
    }
}

#[derive(Debug)]
pub enum SlotIssue {
    // in use, but the layout is not what we expect
    Layout,
    Entry(SaveError),
}

#[derive(Debug)]
pub struct SlotProblem {
    pub slot: usize,
    pub issue: SlotIssue,
}

impl SlotProblem {
    // The game was most likely writing the save at that moment.
    pub fn busy(&self) -> bool {
        matches!(self.issue, SlotIssue::Entry(SaveError::ChecksumMismatch(_)))
    }
}

impl std::fmt::Display for SlotProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} {}: ", tr("slot", "слот"), self.slot + 1)?;
        match &self.issue {
            SlotIssue::Layout => f.write_str(tr(
                "the character data has an unexpected layout",
                "данные персонажа имеют неожиданную структуру",
            )),
            SlotIssue::Entry(e) => write!(f, "{e}"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: u32,
    pub quantity: u32,
}

pub struct Character {
    pub slot: usize,
    pub name: String,
    pub ng_cycle: u16,
    pub inventory: Vec<Item>,
    pub storage: Vec<Item>,
    pub gestures: [bool; GESTURE_COUNT],
}

impl Character {
    pub fn all_items(&self) -> impl Iterator<Item = &Item> {
        self.inventory.iter().chain(self.storage.iter())
    }
}

struct Reader<'a> {
    b: &'a [u8],
}

impl<'a> Reader<'a> {
    fn u16(&self, off: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.b.get(off..off + 2)?.try_into().ok()?))
    }
    fn u32(&self, off: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.b.get(off..off + 4)?.try_into().ok()?))
    }
    fn u64(&self, off: usize) -> Option<u64> {
        Some(u64::from_le_bytes(self.b.get(off..off + 8)?.try_into().ok()?))
    }
    fn utf16(&self, off: usize, max_chars: usize) -> Option<String> {
        let mut units = Vec::new();
        for i in 0..max_chars {
            let u = self.u16(off + i * 2)?;
            if u == 0 {
                break;
            }
            units.push(u);
        }
        Some(String::from_utf16_lossy(&units))
    }
}

struct Entry<'a> {
    name: String,
    data: &'a [u8],
}

fn read_bnd4(file: &[u8]) -> Result<Vec<Entry<'_>>, SaveError> {
    let r = Reader { b: file };
    if file.get(0..4) != Some(b"BND4") {
        return Err(SaveError::NotDs3Save);
    }
    let bad = || SaveError::BadHeader;
    let count = r.u32(0x0C).ok_or_else(bad)? as usize;
    let header_size = r.u64(0x20).ok_or_else(bad)?;
    // the game writes 0x20; the limits only keep the arithmetic below in range
    if count > 64 || !(0x18..=0x100).contains(&header_size) {
        return Err(bad());
    }
    let header_size = header_size as usize;
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let h = 0x40 + i * header_size;
        let size = usize::try_from(r.u64(h + 0x08).ok_or_else(bad)?).map_err(|_| bad())?;
        let data_off = r.u32(h + 0x10).ok_or_else(bad)? as usize;
        let name_off = r.u32(h + 0x14).ok_or_else(bad)? as usize;
        let data = data_off.checked_add(size).and_then(|end| file.get(data_off..end)).ok_or_else(bad)?;
        let name = r.utf16(name_off, 64).ok_or_else(bad)?;
        entries.push(Entry { name, data });
    }
    Ok(entries)
}

fn decrypt_entry(e: &Entry) -> Result<Vec<u8>, SaveError> {
    if e.data.len() < 32 || !(e.data.len() - 32).is_multiple_of(16) {
        return Err(SaveError::BadEntry(e.name.clone()));
    }
    if Md5::digest(&e.data[16..]).as_slice() != &e.data[..16] {
        return Err(SaveError::ChecksumMismatch(e.name.clone()));
    }
    let iv: [u8; 16] = e.data[16..32].try_into().unwrap();
    let mut buf = e.data[32..].to_vec();
    Aes128CbcDec::new(&DS3_KEY.into(), &iv.into())
        .decrypt_padded_mut::<NoPadding>(&mut buf)
        .map_err(|_| SaveError::BadEntry(e.name.clone()))?;
    Ok(buf)
}

// 16-byte records: handle, id, quantity, index. Handle type nibble
// (8 weapon, 9 armor, A ring, B goods) must match the id category (0, 1, 2, 4).
fn read_item_grid(r: &Reader, start: usize, len: usize) -> Vec<Item> {
    let mut items = Vec::new();
    let mut off = start;
    while off + 16 <= start + len {
        let (Some(handle), Some(id), Some(quantity)) = (r.u32(off), r.u32(off + 4), r.u32(off + 8))
        else {
            break;
        };
        let category = match handle >> 28 {
            0x8 => Some(0x0),
            0x9 => Some(0x1),
            0xA => Some(0x2),
            0xB => Some(0x4),
            _ => None,
        };
        if category == Some(id >> 28) && quantity > 0 {
            items.push(Item { id, quantity });
        }
        off += 16;
    }
    items
}

// Ok(None): the slot is empty. Err: the slot is in use but its layout is not what we expect.
fn parse_slot(slot: usize, data: &[u8]) -> Result<Option<Character>, ()> {
    parse_slot_inner(slot, data).ok_or(())
}

fn parse_slot_inner(slot: usize, data: &[u8]) -> Option<Option<Character>> {
    let r = Reader { b: data };

    // 6144 item instances: 60 bytes for weapons and armor, 8 for the rest
    let mut off = 0x70;
    for _ in 0..6144 {
        let handle = r.u32(off)?;
        off += 8;
        if handle != 0 && matches!(handle & 0xF000_0000, 0x8000_0000 | 0x9000_0000) {
            off += 52;
        }
    }
    // 1920 regular slots, 4 bytes, 256 key item slots
    let inventory_start = off + 0x13F + 0x1DD;
    let inventory_len = 0x8808;
    let regular_len = 1920 * 16;
    let key_items_start = inventory_start + regular_len + 4;
    let key_items_len = 256 * 16;
    let counter = inventory_start + inventory_len + 0x11C;
    let table1_len = r.u32(counter)? as usize;
    if table1_len > 0x10000 {
        return None;
    }
    let storage_start = counter + 4 + table1_len * 8 + 0x18C + 4;
    let storage_len = 0x8800;
    let gestures_start = storage_start + storage_len + 0xC;
    let gestures_end = gestures_start + GESTURE_COUNT * 4;
    let table2_len = r.u32(gestures_end)? as usize;
    if table2_len > 0x10000 {
        return None;
    }
    let ng_cycle = r.u16(gestures_end + 4 + table2_len * 4 + 0x92)?;

    let name = r.utf16(inventory_start.checked_sub(0x2A4)?, 16)?;
    if name.trim().is_empty() {
        return Some(None);
    }

    // (n << 16) | ((n + 1) * 2 + unlocked)
    let mut gestures = [false; GESTURE_COUNT];
    for (i, g) in gestures.iter_mut().enumerate() {
        let v = r.u32(gestures_start + i * 4)?;
        if (v >> 16) as usize != i || (v & 0xFFFF) >> 1 != i as u32 + 1 {
            return None;
        }
        *g = v & 1 == 1;
    }

    Some(Some(Character {
        slot,
        name,
        ng_cycle,
        inventory: read_item_grid(&r, inventory_start, regular_len)
            .into_iter()
            .chain(read_item_grid(&r, key_items_start, key_items_len))
            .collect(),
        storage: read_item_grid(&r, storage_start, storage_len),
        gestures,
    }))
}

pub struct Loaded {
    pub characters: Vec<Character>,
    // Slots that are in use but could not be read.
    pub problems: Vec<SlotProblem>,
}

// One bad slot does not hide the others: it is reported in `problems`.
// Fails only when the file itself is unreadable or no slot could be read at all.
pub fn read_characters(file: &[u8]) -> Result<Loaded, SaveError> {
    let entries = read_bnd4(file)?;
    let mut characters = Vec::new();
    let mut problems = Vec::new();
    let mut found = false;
    for slot in 0..SLOT_COUNT {
        let wanted = format!("USER_DATA{slot:03}");
        let Some(entry) = entries.iter().find(|e| e.name == wanted) else {
            continue;
        };
        found = true;
        match decrypt_entry(entry).map(|data| parse_slot(slot, &data)) {
            Ok(Ok(Some(c))) => characters.push(c),
            Ok(Ok(None)) => {}
            Ok(Err(())) => problems.push(SlotProblem { slot, issue: SlotIssue::Layout }),
            Err(e) => problems.push(SlotProblem { slot, issue: SlotIssue::Entry(e) }),
        }
    }
    if !found {
        return Err(SaveError::NoSlots);
    }
    if characters.is_empty() && !problems.is_empty() {
        return Err(SaveError::NoReadableSlot(problems));
    }
    Ok(Loaded { characters, problems })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use aes::cipher::BlockEncryptMut;

    // testdata/ is not in the repository (it holds a real save); these tests skip without it.
    fn sample() -> Option<Vec<u8>> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/DS30000.sl2")).ok()
    }

    const RING: u32 = 0x2000_4E20;

    // One character slot laid out the way `parse_slot` reads it: no item instances,
    // a name, one ring in the inventory, gestures 0 and 2 unlocked, NG+2.
    fn synthetic_slot(name: &str) -> Vec<u8> {
        let mut d = vec![0u8; 0x30000];
        let put32 = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let inventory_start = 0x70 + 6144 * 8 + 0x13F + 0x1DD;
        for (i, u) in name.encode_utf16().enumerate() {
            let at = inventory_start - 0x2A4 + i * 2;
            d[at..at + 2].copy_from_slice(&u.to_le_bytes());
        }
        put32(&mut d, inventory_start, 0xA000_0001);
        put32(&mut d, inventory_start + 4, RING);
        put32(&mut d, inventory_start + 8, 1);
        let counter = inventory_start + 0x8808 + 0x11C;
        let storage_start = counter + 4 + 0x18C + 4;
        let gestures_start = storage_start + 0x8800 + 0xC;
        for i in 0..GESTURE_COUNT {
            let unlocked = (i == 0 || i == 2) as u32;
            put32(&mut d, gestures_start + i * 4, (i as u32) << 16 | ((i as u32 + 1) * 2 + unlocked));
        }
        let gestures_end = gestures_start + GESTURE_COUNT * 4;
        d[gestures_end + 4 + 0x92..][..2].copy_from_slice(&2u16.to_le_bytes());
        d
    }

    // MD5 of IV + data, IV, AES-128-CBC data: what the game writes.
    fn encrypt(plain: &[u8]) -> Vec<u8> {
        let iv = [7u8; 16];
        let mut data = plain.to_vec();
        let n = data.len();
        cbc::Encryptor::<aes::Aes128>::new(&DS3_KEY.into(), &iv.into())
            .encrypt_padded_mut::<NoPadding>(&mut data, n)
            .unwrap();
        let mut rest = iv.to_vec();
        rest.extend_from_slice(&data);
        let mut out = Md5::digest(&rest).to_vec();
        out.extend_from_slice(&rest);
        out
    }

    // A BND4 file with the given entries, header layout as `read_bnd4` reads it.
    fn bnd4_file(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let header_size = 0x20;
        let names_at = 0x40 + entries.len() * header_size;
        let mut names = Vec::new();
        let mut name_offs = Vec::new();
        for (name, _) in entries {
            name_offs.push(names_at + names.len());
            for u in name.encode_utf16().chain([0]) {
                names.extend_from_slice(&u.to_le_bytes());
            }
        }
        let mut data_at = names_at + names.len();
        let mut f = vec![0u8; 0x40];
        f[..4].copy_from_slice(b"BND4");
        f[0x0C..0x10].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        f[0x20..0x28].copy_from_slice(&(header_size as u64).to_le_bytes());
        for (i, (_, data)) in entries.iter().enumerate() {
            let mut h = vec![0u8; header_size];
            h[0x08..0x10].copy_from_slice(&(data.len() as u64).to_le_bytes());
            h[0x10..0x14].copy_from_slice(&(data_at as u32).to_le_bytes());
            h[0x14..0x18].copy_from_slice(&(name_offs[i] as u32).to_le_bytes());
            f.extend_from_slice(&h);
            data_at += data.len();
        }
        f.extend_from_slice(&names);
        for (_, data) in entries {
            f.extend_from_slice(data);
        }
        f
    }

    pub(crate) fn synthetic_save() -> Vec<u8> {
        bnd4_file(&[
            ("USER_DATA000", encrypt(&synthetic_slot("Ashen One"))),
            ("USER_DATA001", encrypt(&vec![0u8; 0x30000])),
        ])
    }

    #[test]
    fn reads_synthetic_save() {
        let l = read_characters(&synthetic_save()).unwrap();
        assert!(l.problems.is_empty());
        assert_eq!(l.characters.len(), 1, "slot 2 is empty");
        let c = &l.characters[0];
        assert_eq!((c.slot, c.name.as_str(), c.ng_cycle), (0, "Ashen One", 2));
        assert!(c.all_items().any(|it| it.id == RING && it.quantity == 1));
        assert!(c.gestures[0] && !c.gestures[1] && c.gestures[2]);
    }

    // A damaged or truncated file is reported, never a crash. Tests build without
    // optimizations, so an arithmetic overflow here would panic.
    #[test]
    fn damaged_files_never_panic() {
        let file = synthetic_save();
        let header_end = 0x40 + 2 * 0x20 + 64;
        for at in 0..header_end {
            for v in [0x00, 0xFF] {
                let mut f = file.clone();
                f[at] = v;
                let _ = read_characters(&f);
            }
        }
        for len in (0..file.len()).step_by(997) {
            let _ = read_characters(&file[..len]);
        }
    }

    // Well encrypted, but not character data: that slot is a problem, the others still load.
    #[test]
    fn garbage_slot_is_reported() {
        for fill in [0xFFu8, 0x80, 0x01] {
            let f = bnd4_file(&[
                ("USER_DATA000", encrypt(&synthetic_slot("Ashen One"))),
                ("USER_DATA001", encrypt(&vec![fill; 0x30000])),
            ]);
            let l = read_characters(&f).unwrap();
            assert_eq!(l.characters.len(), 1);
            assert!(matches!(l.problems[..], [SlotProblem { slot: 1, issue: SlotIssue::Layout }]), "fill {fill:#x}");
        }
    }

    #[test]
    fn huge_sizes_in_header() {
        let mut f = synthetic_save();
        f[0x20..0x28].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(read_characters(&f), Err(SaveError::BadHeader)));
        let mut f = synthetic_save();
        f[0x40 + 0x08..0x40 + 0x10].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(matches!(read_characters(&f), Err(SaveError::BadHeader)));
    }

    #[test]
    fn not_a_save() {
        assert!(matches!(read_characters(b"hello"), Err(SaveError::NotDs3Save)));
        assert!(matches!(read_characters(b"BND4"), Err(SaveError::BadHeader)));
    }

    #[test]
    fn reads_sample() {
        let Some(file) = sample() else { return };
        let l = read_characters(&file).unwrap();
        assert!(!l.characters.is_empty());
        assert!(l.problems.is_empty());
    }

    #[test]
    fn one_bad_slot_keeps_the_others() {
        let Some(mut file) = sample() else { return };
        let good = read_characters(&file).unwrap().characters.len();
        let entries = read_bnd4(&file).unwrap();
        let first = entries.iter().find(|e| e.name == "USER_DATA000").unwrap();
        let at = first.data.as_ptr() as usize - file.as_ptr() as usize + 100;
        file[at] ^= 0xFF;
        let l = read_characters(&file).unwrap();
        assert_eq!(l.characters.len(), good - 1);
        assert_eq!(l.problems.len(), 1);
        assert!(l.problems[0].busy());
    }
}
