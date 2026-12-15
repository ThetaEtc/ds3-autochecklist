# Dark Souls 3 AutoChecklist

Shows what you still need for the Dark Souls III collection achievements
(gestures, sorceries, pyromancies, miracles, rings, infusions), read
straight from your save file.

[![Download ds3-autochecklist.exe](https://img.shields.io/badge/Download-ds3--autochecklist.exe-d1ad5c?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/ThetaEtc/ds3-autochecklist/releases/latest/download/ds3-autochecklist.exe)

![The checklist: rings still missing, with where to find them](docs/screenshot-rings.png)

## How to start

1. Click the **Download** button above. You get one file, `ds3-autochecklist.exe`.
   Nothing to install or unpack.
2. Double-click it. The checklist opens in your browser.
3. If Windows shows "Windows protected your PC", click **More info**, then
   **Run anyway**. The program is not signed, so Windows does not know it yet.
   Your browser may also ask whether to keep the file: choose **Keep**.

## How it works

Double-click `ds3-autochecklist.exe`. It finds your save in
`%APPDATA%\DarkSoulsIII` by itself and opens the report in your browser
(English or Russian). You can also drag a `DS30000.sl2` file onto the exe.

While the page is open the program keeps running in the background and serves
it at `http://127.0.0.1:47213/`, reachable only from your own computer. The
Refresh button reads the save again, so you can keep the page open while you
play. About three minutes after you close the tab the program exits by itself.

The page in Russian, with a hint for a gem that is already in the inventory:

![Infusions: which gems you already have and where to find the rest](docs/screenshot-infusions.png)

## Your marks are kept in the browser

You can mark an item as found or missing by hand (for example a ring you sold).
These marks are not written to the save or to any file: your browser keeps them,
separately for each character. They stay after Refresh, after closing the tab and
after restarting the computer, but you lose them or do not see them when:

- you open the page in a different browser (each browser keeps its own marks);
- you clear the browser's history with "cookies and site data", or the browser
  clears it by itself when it closes;
- you use a private (incognito) window: the marks are gone when it closes;
- the report opens as a file instead of `http://127.0.0.1:47213/` (this happens
  when the port is busy): that page has its own, separate marks.

So keep using the same browser, and do not mark many items in a private window.

## Safe to use

The program only reads the save file. It never writes to it, and it never
touches the running game or its memory, so it cannot get you banned.

It also reads (never changes) Steam's local achievement cache in
`Steam\appcache\stats` to show which achievements you already have. No Steam
login or API key is needed. Achievement icons are loaded from Steam's own image
server when you open the page; without internet you see simple placeholders.

Item icons, official item names and short descriptions (English and Russian)
are read from your own Dark Souls III install, found through your Steam
libraries. None of them are included in this program: the icons are
saved next to the report in `%LOCALAPPDATA%\ds3-autochecklist\icons`. The game
files are only read, never changed. Without the game installed the page still
works, just with placeholder icons.

The title logo comes from the same install, and the picture behind it from
Steam's own library cache (`Steam\appcache\librarycache`); both are copied to the
same folder.

## Limits

- Items you sold or threw away are not counted, because the save no longer has them.
  Mark them by hand on the page.
- An infusion counts only if you still have a weapon with it.

## If something goes wrong

The program keeps a log in `%LOCALAPPDATA%\ds3-autochecklist\log.txt`. Attach it
when you report a problem.

Each release also has a `ds3-autochecklist.exe.sha256` file. To check that your
download is intact, run this in PowerShell in the folder with the exe and compare
the result with that file:

```powershell
Get-FileHash ds3-autochecklist.exe -Algorithm SHA256
```

## Building from source

You need Windows, [Rust](https://rustup.rs) and the Windows SDK (it comes with
the Visual Studio C++ build tools; its resource compiler puts the icon into the exe).

```
cargo test
cargo build --release
```

The exe is `target\release\ds3-autochecklist.exe`. `cargo run -- --text` prints
the checklist to the console instead of opening the browser.

To publish a release, set the version in `Cargo.toml`, commit, and push a tag
such as `v0.2.0`: GitHub Actions tests the code, builds the exe and attaches it,
with its checksum, to the release of that tag.

## Credits

- Item IDs: [Archipelago](https://github.com/ArchipelagoMW/Archipelago), `worlds/dark_souls_3` (MIT)
- Achievement lists and hints: [dark-souls-3-cheat-sheet](https://github.com/ZKjellberg/dark-souls-3-cheat-sheet) by ZKjellberg (MIT)
- Save layout: [Dark Souls 3 Save Editor](https://github.com/alfizari/Dark-Souls-3-Save-Editor-PS4-PC) by alfizari (MIT)
- Public keys of the game archive headers (`data/archive_keys.txt`) and archive layout:
  [BinderTool](https://github.com/Atvaark/BinderTool) by Atvaark (MIT)
- Gesture table order: [The Grand Archives DS3 table](https://github.com/The-Grand-Archives/Dark-Souls-III-CT-TGA)
- Locations, effects and Russian names: [Dark Souls Wiki on Fandom](https://darksouls.fandom.com/wiki/Dark_Souls_III)
  ([RU](https://darksouls.fandom.com/ru/)), by its contributors, CC BY-SA 3.0.
  `data/wiki.json` is distributed under CC BY-SA 3.0; the rest of the project is MIT.
  `tools/` holds the one-off scripts that built it.
- Title font: [Cinzel](https://github.com/NDISCOVER/Cinzel) by The Cinzel Project Authors, SIL Open Font License 1.1 (`data/fonts/OFL.txt`).
- Heading font: [EB Garamond](https://github.com/octaviopardo/EBGaramond12) by The EB Garamond Project Authors, SIL Open Font License 1.1 (`data/fonts/OFL-EBGaramond.txt`).
- Program icon: the "The Dark Soul" achievement picture from Steam, © Bandai Namco
  Entertainment / FromSoftware, with a tick added (`tools/make_icon.ps1`). It is not
  covered by the MIT license.
- Screenshots in `docs/`: they show art from the game and from Steam, © Bandai Namco
  Entertainment / FromSoftware, not covered by the MIT license.

Unofficial fan-made tool, not affiliated with FromSoftware or Bandai Namco.
