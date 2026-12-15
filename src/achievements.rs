// Item ids: Archipelago (worlds/dark_souls_3/Items.py), MIT.
// Achievement lists and hints: ZKjellberg/dark-souls-3-cheat-sheet, MIT.

use std::collections::{HashMap, HashSet};

use crate::save::Character;

const ACHIEVEMENTS_TSV: &str = include_str!("../data/achievements.tsv");
const INFUSIBLE_TSV: &str = include_str!("../data/infusible.tsv");
const SOURCES_TSV: &str = include_str!("../data/sources.tsv");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Gestures,
    Sorceries,
    Pyromancies,
    Miracles,
    Rings,
    Infusion,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Rings,
        Kind::Sorceries,
        Kind::Miracles,
        Kind::Pyromancies,
        Kind::Infusion,
        Kind::Gestures,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Gestures => "Master of Expression",
            Kind::Sorceries => "Master of Sorceries",
            Kind::Pyromancies => "Master of Pyromancies",
            Kind::Miracles => "Master of Miracles",
            Kind::Rings => "Master of Rings",
            Kind::Infusion => "Master of Infusion",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Kind::Gestures => "gestures",
            Kind::Sorceries => "sorceries",
            Kind::Pyromancies => "pyromancies",
            Kind::Miracles => "miracles",
            Kind::Rings => "rings",
            Kind::Infusion => "infusion",
        }
    }

    fn from_id(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Base,
    NgPlus,
    NgPlusPlus,
    Dlc,
}

impl Tag {
    pub fn id(self) -> &'static str {
        match self {
            Tag::Base => "base",
            Tag::NgPlus => "ng+",
            Tag::NgPlusPlus => "ng++",
            Tag::Dlc => "dlc",
        }
    }
}

pub struct Requirement {
    pub kind: Kind,
    pub key: u32,
    pub name: String,
    pub tag: Tag,
    pub hint: String,
}

impl Requirement {
    pub fn counts_for_achievement(&self) -> bool {
        self.tag != Tag::Dlc
    }
}

pub fn load_requirements() -> Vec<Requirement> {
    ACHIEVEMENTS_TSV
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let key = match c[1].strip_prefix("0x") {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => c[1].parse(),
            }
            .expect("bad key in achievements.tsv");
            Requirement {
                kind: Kind::from_id(c[0]).expect("bad kind in achievements.tsv"),
                key,
                name: c[2].to_string(),
                tag: match c[3] {
                    "ng+" => Tag::NgPlus,
                    "ng++" => Tag::NgPlusPlus,
                    "dlc" => Tag::Dlc,
                    _ => Tag::Base,
                },
                hint: c[4].to_string(),
            }
        })
        .collect()
}

fn hex_id(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()
}

fn infusible_bases() -> HashSet<u32> {
    INFUSIBLE_TSV
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| hex_id(l.split('\t').next()?))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Tome,
    Soul,
    Gem,
}

impl SourceKind {
    pub fn id(self) -> &'static str {
        match self {
            SourceKind::Tome => "tome",
            SourceKind::Soul => "soul",
            SourceKind::Gem => "gem",
        }
    }
}

pub struct Source {
    pub id: u32,
    pub name: String,
    pub kind: SourceKind,
    // who takes a tome: "Irina", "Irina/Karla"...
    pub to: Option<String>,
}

pub fn load_sources() -> Vec<Source> {
    SOURCES_TSV
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            Some(Source {
                id: hex_id(c.first()?)?,
                name: c.get(1)?.to_string(),
                kind: match *c.get(2)? {
                    "tome" => SourceKind::Tome,
                    "soul" => SourceKind::Soul,
                    _ => SourceKind::Gem,
                },
                to: c.get(3).filter(|t| !t.is_empty()).map(|t| t.to_string()),
            })
        })
        .collect()
}

// The cheat sheet spells some names in two ways.
fn loose(s: &str) -> String {
    s.to_lowercase().replace("the ", "")
}

pub fn source_for<'a>(r: &Requirement, sources: &'a [Source]) -> Option<&'a Source> {
    let hint = loose(&r.hint);
    sources.iter().find(|s| match s.kind {
        SourceKind::Tome => r.hint.contains(&format!("Requires {}", s.name)),
        SourceKind::Soul => hint.contains(&loose(&s.name)),
        SourceKind::Gem => r.kind == Kind::Infusion && s.name == format!("{} Gem", r.name),
    })
}

// An infusion counts only while some weapon still has it: the save keeps no history.
pub struct Progress {
    owned_items: HashMap<u32, u32>,
    infusions: HashSet<u32>,
    gestures: Vec<bool>,
}

impl Progress {
    pub fn of(c: &Character) -> Progress {
        let bases = infusible_bases();
        let mut infusions = HashSet::new();
        let mut owned_items = HashMap::new();
        for it in c.all_items() {
            *owned_items.entry(it.id).or_insert(0) += it.quantity;
            if it.id >> 28 != 0 {
                continue;
            }
            let rest = it.id % 10_000;
            let base = it.id - rest;
            let infusion = rest / 100 * 100;
            if infusion > 0 && bases.contains(&base) {
                infusions.insert(infusion);
            }
        }
        Progress { owned_items, infusions, gestures: c.gestures.to_vec() }
    }

    pub fn has(&self, r: &Requirement) -> bool {
        match r.kind {
            Kind::Gestures => self.gestures.get(r.key as usize).copied().unwrap_or(false),
            Kind::Infusion => self.infusions.contains(&r.key),
            _ => self.owned_items.contains_key(&r.key),
        }
    }

    pub fn count(&self, id: u32) -> u32 {
        self.owned_items.get(&id).copied().unwrap_or(0)
    }
}
