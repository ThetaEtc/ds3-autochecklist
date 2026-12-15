use std::collections::HashMap;
use std::fmt::Write;

use crate::achievements::{source_for, Kind, Progress, Requirement, Source};
use crate::gamefiles::GameItem;
use crate::save::Character;
use crate::steam::Achievement;

const TEMPLATE: &str = include_str!("report.html");
const WIKI_JSON: &str = include_str!("../data/wiki.json");
const HINTS_RU: &str = include_str!("../data/hints_ru.tsv");

// Russian "where to find it" for items whose data has none (gestures, infusions...).
fn hint_ru(key: &str) -> Option<&'static str> {
    HINTS_RU.lines().filter(|l| !l.starts_with('#')).find_map(|l| l.strip_prefix(key)?.strip_prefix('\t'))
}

const MORTAL_NPCS: &[&str] = &[
    "Yoel", "Yuria", "Orbeck", "Cornyx", "Karla", "Irina", "Eygon", "Greirat", "Patches",
    "Siegward", "Anri", "Horace", "Leonhard", "Sirris", "Hawkwood", "Andre", "Tsorig",
    "Heysel", "Gotthard", "Pale Shade", "Friede", "Hodrick",
];

pub struct Account<'a> {
    pub label: String,
    // Stable id (the Steam id folder of the save) for the marks kept in the browser.
    pub id: String,
    pub characters: &'a [Character],
    pub achievements: Option<Vec<Achievement>>,
}

// Something the user should know about, listed behind the notices button of the page.
// `code` picks the explanation in report.html; `arg` goes into it (a slot number, "12/322");
// `detail` is the technical part (a path, an error message) in English and Russian,
// because the page can switch languages.
#[derive(Clone, PartialEq)]
pub struct Notice {
    pub code: &'static str,
    pub arg: String,
    pub detail: (String, String),
}

impl Notice {
    pub fn new(code: &'static str, arg: impl Into<String>) -> Notice {
        Notice { code, arg: arg.into(), detail: Default::default() }
    }

    // The same text in both languages, such as a path.
    pub fn plain(mut self, detail: impl Into<String>) -> Notice {
        let d = detail.into();
        self.detail = (d.clone(), d);
        self
    }

    pub fn detail(mut self, make: impl Fn() -> String) -> Notice {
        self.detail = crate::both(make);
        self
    }
}

fn notices_json(j: &mut String, list: &[Notice]) {
    j.push('[');
    for (i, n) in list.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        write!(j, "{{\"c\":\"{}\",\"a\":", n.code).unwrap();
        json_str(j, &n.arg);
        j.push_str(",\"den\":");
        json_str(j, &n.detail.0);
        j.push_str(",\"dru\":");
        json_str(j, &n.detail.1);
        j.push('}');
    }
    j.push(']');
}

fn achievements_json(j: &mut String, list: &[Achievement]) {
    j.push('[');
    for (i, a) in list.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        j.push_str("{\"id\":");
        json_str(j, &a.api_name);
        for (k, v) in [
            ("en", &a.name_en),
            ("ru", &a.name_ru),
            ("den", &a.desc_en),
            ("dru", &a.desc_ru),
            ("icon", &a.icon),
        ] {
            write!(j, ",\"{k}\":").unwrap();
            json_str(j, v);
        }
        match a.unlocked_at {
            Some(t) => write!(j, ",\"got\":{t}}}").unwrap(),
            None => j.push_str(",\"got\":null}"),
        }
    }
    j.push(']');
}

fn json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 => {
                write!(out, "\\u{:04x}", c as u32).unwrap();
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

const NPC_GIVES: &[&str] = &[
    "sold by", "purchased from", "given by", "received", "talk to", "talking to", "questline",
    "obtained from", "acquired by", "obtained by killing", "summon",
];

fn depends_on_npc(r: &Requirement) -> bool {
    let hint = r.hint.to_lowercase();
    MORTAL_NPCS.iter().any(|n| r.hint.contains(n)) && NPC_GIVES.iter().any(|w| hint.contains(w))
}

fn item_json(j: &mut String, r: &Requirement, p: &Progress, sources: &[Source]) {
    let have = p.has(r);
    write!(j, "{{\"a\":\"{}\",\"k\":", r.kind.id()).unwrap();
    json_str(j, &format!("{}|{}", r.kind.id(), r.name));
    j.push_str(",\"n\":");
    json_str(j, &r.name);
    j.push_str(",\"h\":");
    json_str(j, &r.hint);
    if let Some(h) = hint_ru(&format!("{}|{}", r.kind.id(), r.name)) {
        j.push_str(",\"hr\":");
        json_str(j, h);
    }
    write!(j, ",\"t\":\"{}\",\"have\":{},\"npc\":{}", r.tag.id(), have, depends_on_npc(r)).unwrap();

    if let Some(s) = source_for(r, sources) {
        let count = p.count(s.id);
        if r.kind == Kind::Infusion {
            write!(j, ",\"gems\":{count}").unwrap();
        }
        if !have && count > 0 {
            write!(j, ",\"src\":{{\"kind\":\"{}\",\"name\":", s.kind.id()).unwrap();
            json_str(j, &s.name);
            if let Some(to) = &s.to {
                j.push_str(",\"to\":");
                json_str(j, to);
            }
            j.push('}');
        }
    }
    j.push('}');
}

fn game_json(game: &HashMap<String, GameItem>) -> String {
    let mut j = String::from("{");
    for (i, (key, g)) in game.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        json_str(&mut j, key);
        j.push_str(":{");
        let mut first = true;
        for (k, v) in [
            ("i", &g.icon),
            ("en", &g.name_en),
            ("ru", &g.name_ru),
            ("ien", &g.info_en),
            ("iru", &g.info_ru),
        ] {
            if let Some(v) = v {
                if !first {
                    j.push(',');
                }
                first = false;
                write!(j, "\"{k}\":").unwrap();
                json_str(&mut j, v);
            }
        }
        j.push('}');
    }
    j.push('}');
    j
}

const FONT: &[u8] = include_bytes!("../data/fonts/cinzel-latin.woff2");
const SERIF_LATIN: &[u8] = include_bytes!("../data/fonts/ebgaramond-600-latin.woff2");
const SERIF_CYRILLIC: &[u8] = include_bytes!("../data/fonts/ebgaramond-600-cyrillic.woff2");
const FAVICON: &[u8] = include_bytes!("../data/favicon.png");

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn render(
    accounts: &[Account],
    reqs: &[Requirement],
    sources: &[Source],
    game: &HashMap<String, GameItem>,
    generated: &str,
    notices: &[Notice],
) -> String {
    let mut j = String::from("{\"generated\":");
    json_str(&mut j, generated);
    write!(j, ",\"version\":\"{}\",\"log\":", env!("CARGO_PKG_VERSION")).unwrap();
    json_str(&mut j, &crate::log::path().map(|p| p.display().to_string()).unwrap_or_default());
    j.push_str(",\"notices\":");
    notices_json(&mut j, notices);
    j.push_str(",\"cats\":[");
    for (i, kind) in Kind::ALL.iter().enumerate() {
        if i > 0 {
            j.push(',');
        }
        write!(j, "{{\"id\":\"{}\",\"ach\":", kind.id()).unwrap();
        json_str(&mut j, kind.title());
        j.push('}');
    }
    j.push_str("],\"characters\":[");
    let mut first = true;
    for acc in accounts {
        for c in acc.characters {
            if !first {
                j.push(',');
            }
            first = false;
            let p = Progress::of(c);
            j.push_str("{\"name\":");
            json_str(&mut j, &c.name);
            write!(j, ",\"slot\":{},\"ng\":{},\"account\":", c.slot + 1, c.ng_cycle).unwrap();
            json_str(&mut j, &acc.label);
            j.push_str(",\"acc\":");
            json_str(&mut j, &acc.id);
            j.push_str(",\"steam\":");
            match &acc.achievements {
                Some(list) => achievements_json(&mut j, list),
                None => j.push_str("null"),
            }
            j.push_str(",\"items\":[");
            for (ii, r) in reqs.iter().filter(|r| r.counts_for_achievement()).enumerate() {
                if ii > 0 {
                    j.push(',');
                }
                item_json(&mut j, r, &p, sources);
            }
            j.push_str("]}");
        }
    }
    j.push_str("]}");
    fill(
        TEMPLATE,
        &[
            ("/*DATA*/null", j),
            // "</" would end the <script> block
            ("/*WIKI*/null", WIKI_JSON.replace("</", "<\\/")),
            ("/*GAME*/null", game_json(game).replace("</", "<\\/")),
            ("/*FAVICON*/", format!("data:image/png;base64,{}", base64(FAVICON))),
            ("/*FONT*/", format!("data:font/woff2;base64,{}", base64(FONT))),
            ("/*SERIF_LATIN*/", format!("data:font/woff2;base64,{}", base64(SERIF_LATIN))),
            ("/*SERIF_CYRILLIC*/", format!("data:font/woff2;base64,{}", base64(SERIF_CYRILLIC))),
        ],
    )
}

// Puts each value where its placeholder is in the template, in one pass. Placeholders are
// looked up in the template only, never in values already put in: a character name from
// the save such as "/*WIKI*/null" stays text.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut at: Vec<(usize, &str, &str)> = values
        .iter()
        .map(|(ph, v)| {
            let pos = template.find(ph).unwrap_or_else(|| panic!("{ph} missing in report.html"));
            (pos, *ph, v.as_str())
        })
        .collect();
    at.sort_by_key(|&(pos, ..)| pos);
    let mut out = String::with_capacity(template.len() + values.iter().map(|(_, v)| v.len()).sum::<usize>());
    let mut rest = 0;
    for (pos, ph, v) in at {
        out.push_str(&template[rest..pos]);
        out.push_str(v);
        rest = pos + ph.len();
    }
    out.push_str(&template[rest..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::achievements::{load_requirements, load_sources};
    use crate::save::GESTURE_COUNT;

    fn page_for(name: &str) -> String {
        let c = Character {
            slot: 0,
            name: name.into(),
            ng_cycle: 0,
            inventory: Vec::new(),
            storage: Vec::new(),
            gestures: [false; GESTURE_COUNT],
        };
        let chars = [c];
        let acc = Account { label: String::new(), id: String::new(), characters: &chars, achievements: None };
        render(&[acc], &load_requirements(), &load_sources(), &HashMap::new(), "2026-01-01 00:00", &[])
    }

    // A character name is free text from the save: it must stay data, even when it
    // looks like one of the template's placeholders.
    #[test]
    fn name_like_a_placeholder_stays_data() {
        for name in ["/*WIKI*/null", "/*GAME*/null", "/*FONT*/", "/*DATA*/null"] {
            let page = page_for(name);
            assert!(page.contains("const WIKI = {"), "{name}: wiki data not in place");
            assert!(page.contains("const GAME = {"), "{name}: game data not in place");
            assert!(page.contains("src:url(data:font/woff2;base64,"), "{name}: font not in place");
            assert!(!page.contains("/*WIKI*/null;") && !page.contains("/*GAME*/null ||"), "{name}");
        }
    }

    #[test]
    fn name_cannot_close_the_script() {
        let page = page_for("</script><b>x");
        assert!(!page.contains("</script><b>x"));
    }
}
