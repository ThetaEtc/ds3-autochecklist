# Dark Souls 3 AutoChecklist

Shows what you still need for the Dark Souls III collection achievements
(gestures, sorceries, pyromancies, miracles, rings, infusions), read
straight from your save file.

Double-click `ds3-autochecklist.exe`. It finds your save in
`%APPDATA%\DarkSoulsIII` by itself and opens the report in your browser
(English or Russian). You can also drag a `DS30000.sl2` file onto the exe.

While the page is open the program keeps running in the background and serves
it at `http://127.0.0.1:47213/`, reachable only from your own computer. The
Refresh button reads the save again, so you can keep the page open while you
play. About three minutes after you close the tab the program exits by itself.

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
- An infusion counts only if you still have a weapon with it.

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
- Title font: [Cinzel](https://github.com/NDISCOVER/Cinzel) by The Cinzel Project Authors, SIL Open Font License 1.1 (`data/fonts/OFL.txt`).
- Heading font: [EB Garamond](https://github.com/octaviopardo/EBGaramond12) by The EB Garamond Project Authors, SIL Open Font License 1.1 (`data/fonts/OFL-EBGaramond.txt`).
  `tools/` holds the one-off scripts that built it.
- Program icon: the "The Dark Soul" achievement picture from Steam, © Bandai Namco
  Entertainment / FromSoftware, with a tick added (`tools/make_icon.ps1`). It is not
  covered by the MIT license.

Unofficial fan-made tool, not affiliated with FromSoftware or Bandai Namco.
