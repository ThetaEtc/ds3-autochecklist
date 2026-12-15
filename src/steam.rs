// appcache\stats\UserGameStatsSchema_374320.bin and UserGameStats_<account id>_374320.bin.
// The account id is the low 32 bits of the Steam ID the save folder is named after.

use std::fs;
use std::path::{Path, PathBuf};

use crate::vdf::{self, Value};
use crate::win;

const APP_ID: &str = "374320";

pub struct Achievement {
    pub api_name: String,
    pub name_en: String,
    pub name_ru: String,
    pub desc_en: String,
    pub desc_ru: String,
    pub icon: String,
    pub unlocked_at: Option<i64>,
}

// A leftover registry value after Steam was removed does not count.
pub fn steam_dir() -> Option<PathBuf> {
    win::registry_string(r"Software\Valve\Steam", "SteamPath")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

// Steam's library art for the game: appcache\librarycache\374320, in newer Steam one folder deeper.
pub fn library_hero(steam: &Path) -> Option<PathBuf> {
    let dir = steam.join("appcache").join("librarycache").join("374320");
    let direct = dir.join("library_hero.jpg");
    if direct.is_file() {
        return Some(direct);
    }
    std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path().join("library_hero.jpg")).find(|p| p.is_file())
}

pub fn account_id_from_save(save: &Path) -> Option<u32> {
    let folder = save.parent()?.file_name()?.to_str()?;
    let id = u64::from_str_radix(folder, 16).ok()?;
    Some(id as u32)
}

fn text(v: &Value, lang: &str) -> String {
    v.get(lang).or_else(|| v.get("english")).and_then(Value::str).unwrap_or_default().to_string()
}

pub struct Loaded {
    pub list: Vec<Achievement>,
    // false: Steam has the achievement list but no progress for this account,
    // so everything is shown as locked.
    pub progress_found: bool,
}

// None: Steam has no readable achievement list for the game on this computer.
pub fn load(steam: &Path, account_id: u32) -> Option<Loaded> {
    let dir = steam.join("appcache").join("stats");
    let schema = vdf::parse(&fs::read(dir.join(format!("UserGameStatsSchema_{APP_ID}.bin"))).ok()?)?;
    let user = fs::read(dir.join(format!("UserGameStats_{account_id}_{APP_ID}.bin")))
        .ok()
        .and_then(|b| vdf::parse(&b));

    let mut list = Vec::new();
    for (stat_id, stat) in schema.path(&[APP_ID, "stats"])?.entries() {
        let Some(bits) = stat.get("bits") else {
            continue;
        };
        let progress = user.as_ref().and_then(|u| u.path(&["cache", stat_id]));
        let mask = progress.and_then(|p| p.get("data")).and_then(Value::int).unwrap_or(0) as u32;
        for (bit, a) in bits.entries() {
            let Ok(bit_no) = bit.parse::<u32>() else {
                continue;
            };
            let Some(display) = a.get("display") else {
                continue;
            };
            let unlocked = bit_no < 32 && mask >> bit_no & 1 == 1;
            let time = progress
                .and_then(|p| p.path(&["AchievementTimes", bit]))
                .and_then(Value::int);
            let Some(name) = display.get("name") else {
                continue;
            };
            let desc = display.get("desc");
            list.push(Achievement {
                api_name: a.get("name").and_then(Value::str).unwrap_or_default().to_string(),
                name_en: text(name, "english"),
                name_ru: text(name, "russian"),
                desc_en: desc.map(|d| text(d, "english")).unwrap_or_default(),
                desc_ru: desc.map(|d| text(d, "russian")).unwrap_or_default(),
                icon: display.get("icon").and_then(Value::str).unwrap_or_default().to_string(),
                unlocked_at: if unlocked { Some(time.unwrap_or(0)) } else { None },
            });
        }
    }
    if list.is_empty() {
        return None;
    }
    list.sort_by(|a, b| a.api_name.cmp(&b.api_name));
    Some(Loaded { list, progress_found: user.is_some() })
}
