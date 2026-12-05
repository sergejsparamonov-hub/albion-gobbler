<p align="center">
  <img src="about.png" alt="Albion Gobbler" width="560">
</p>

<h1 align="center">Albion Gobbler</h1>

<p align="center">
  A small, fast Windows companion for <b>Albion Online</b>.<br>
  It tracks your silver, gathering, fishing and PvE runs, and guides you along safe routes between cities.<br>
  <b>Passive</b> and <b>private</b>: it only reads the game's network traffic on your own PC. No login, no password, no game files touched.
</p>

---

## Features

| Tab | What it does |
|---|---|
| **Today** | Silver gained, spent and net for today, with the sessions of the day. Every login session is saved in a local SQLite database. |
| **Dashboard** | Today's fame, re-spec points, silver, might, favor, faction points and play time, each with a rate per hour, plus a table of the last days. |
| **Zones** | Every zone you visit with the time spent, silver, fame and loot value, and a ranking of the best zones per hour. |
| **Gathering** | Resources you gather (hide, fiber, ore, wood, stone) are logged **automatically** with tier and enchant. You can also add entries by hand. Separate export. |
| **PvE** | Press *Start*, name your run (dungeon, XP farm, Mists...), and everything you pick up is counted. Estimated loot value, "I got ganked" loss form, net result and result per hour. Finished runs are kept with frozen prices. |
| **Fishing** | Every catch is recorded automatically (fish name, amount, price) plus fish that got away. Daily totals for the last 30 days. A small always-on-top window shows the latest catches while you fish. |
| **RoutePlan** | Pick two zones and get the safest route written out zone by zone with exit directions (`Lymhurst -> (exit SE) -> Stagbourne -> ...`), split into stages at every royal city. A small corner window follows you through the zones and warns you if you take a wrong turn. It only guides you, **you** walk the character. |
| **Loot** | Everything you pick up, harvest or fish each day, valued with market prices. |
| **Trade** | Your market sales and purchases, read from the market mails you open in the game. |
| **PvP** | Your deaths (who killed you, guild, zone) and your kills; note what you lost. |
| **Storage** | What was in each bank tab or chest when you last opened it, with the estimated value. |
| **History** | Past days and sessions. |
| **Settings** | Language (English, Russian, Latvian), themes and accent colours, transparency, always-on-top, minimize to tray, start with Windows, large-change alerts, export format (CSV, JSON, XML, Excel), path to the game launcher. |

The Gathering, PvE, Fishing and RoutePlan tabs are locked while the game is not running (orange status at the top).

Also: tray icon (the X button hides the program to the tray), single-instance protection, a *Launch Albion Online* button, a start-up splash screen, window size/position memory, and a built-in changes log (Help menu).

## Download and run

1. Download `albion-gobbler.exe` from the [Releases](../../releases) page (or build it yourself, see below).
2. Start it. Windows asks for **administrator** rights: this is needed to read the game's network traffic (raw sockets).
3. Start Albion Online (windowed or borderless mode is best for the small overlay windows).

Requirements:

- Windows 10 or 11, 64-bit.
- Administrator rights.
- Nothing else to install: no Npcap, no Visual C++ Redistributable, no .NET.
- If your antivirus or firewall asks about network capture, allow it. Everything stays on your PC. The only internet use is looking up market prices (optional *Update prices* button, and automatically for fish).

## How it works

Albion Online sends its game data over UDP using the Photon protocol. Albion Gobbler listens to that traffic on your own machine, decodes the messages it cares about (silver balance, harvesting, loot, fishing, zone changes, death) and stores them locally. It never sends anything to the game and never modifies it.

- **Your data** lives in `%APPDATA%\SilverGobbler\` (`stats.db`, `settings.ini`, `albion-gobbler.log`, exports).
- **Prices** come from the crowd-sourced [Albion Online Data Project](https://www.albion-online-data.com/) through the `curl.exe` that ships with Windows.
- **Item names, zones and routes** are generated from the game's own data files (`items.tsv`, `zones.tsv`, `resources.txt`).

Game patches can move event and item numbers. If something stops being recognized, the log (bottom panel, or the log file) lists the message types the game sent, which makes it quick to fix.

## Build from source

You need [Rust](https://rustup.rs/) (stable, 2024 edition) with the MSVC toolchain.

```powershell
git clone https://github.com/sergejsparamonov-hub/albion-gobbler.git
cd albion-gobbler
cargo test
cargo build --release
```

The executable is `target\release\albion-gobbler.exe`. Release builds embed the icon and the administrator manifest; the C runtime is linked statically (see `.cargo/config.toml`).

Main building blocks: `eframe`/`egui` (UI), `rusqlite` (SQLite, bundled), `socket2` + `windows-sys` (capture and Windows integration), `rust_xlsxwriter` (Excel export), and a Photon / Protocol18 parser written in Rust (`src/photon.rs`).

## Safety and fair play

- Albion Gobbler is **not** a bot. It does not press keys, click, move your character or read the game's memory. Route and fishing windows only show information.
- It is an unofficial fan tool. It is not affiliated with or endorsed by Sandbox Interactive GmbH. *Albion Online* is a trademark of its owner.
- Use it at your own risk and follow the game's rules.

## Credits

- The Photon protocol handling and the idea of passive traffic reading follow the open-source [StatisticsAnalysisTool](https://github.com/Triky313/AlbionOnline-StatisticsAnalysis) by Triky313 (GPL-3.0).
- Market prices: [Albion Online Data Project](https://www.albion-online-data.com/).
- Developer: **Sergey Paramonov**, 2026.

## License

[GPL-3.0](LICENSE). Because parts of the protocol handling are derived from a GPL-3.0 project, this program is released under the same license.
