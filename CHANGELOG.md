# Changes log

## 1.5.0 - 2026-12-18
An update button, and a fix for the small route and fishing windows.
- New: Help > Check for updates (also a button in About). It looks at the latest release on GitHub; a newer version is downloaded, its checksum checked, installed, and the program restarts. Otherwise it says that you have the latest version.
- Fixed: the small route window stretched over the whole screen height. The route and fishing windows now fit their content again.

## 1.4.0 - 2026-12-13
A route planner rebuilt on the game's own world map, Trade amounts that match what the game pays you, and better small route and fishing windows.
- Route planner rebuilt on the game's own world map: `zones.tsv` is now generated from the game's `world.bin` by `tools/gen-zones.ps1` (every zone is blue, yellow, red or black, with its exits and their map sides). The shortest route is the one with the fewest zone changes; with "Only yellow and blue locations" ticked it never enters red or black zones. A wrong turn is no longer reported with a red window and a beep: the route is silently recalculated, like in a navigator.
- Route planner: the three route choices were replaced by one box, "Only yellow and blue locations", checked by default. When it is unchecked the fastest route through any zone is used.
- Trade: the market tax box is gone. Your premium account is read from the game: 4 % tax with premium, 8 % without (8 % is used until the game tells). Sales show what the game paid you: the mail price minus the tax, rounded down (for example 84 968 - 3 399 = 81 569). Every sale keeps the tax it had when it was saved, so a later premium change does not touch old sales; sales saved before the status was known are recalculated once it is.
- Prices: profit uses the same tax (4 % with premium, 8 % without).
- Route window: it opens fully inside the screen (top right) instead of being cut off at the edge, is larger and a little transparent with rounded corners (nothing is cut off any more), and the name of the next zone is big and coloured by its danger. It has a close button (the box on the Routes tab is switched off, tick it again to show the window). The box is on by default and switches itself off when the game closes; tick it again to bring the window back.
- The small Fishing window got the same changes: it opens fully inside the screen, is a little transparent with rounded corners, has a close button, its size follows the content, and its box is on by default and switches off when the game closes.
- The Changes log window has tabs by major version (v 1.x, v 0.x); the newest is shown first.
- The small route and fishing windows fit their height to what they show, so the next zone is never cut off.
- Fixed: the exit from Fort Sterling to Mawar Gorge shows SE like the game (it showed SW).

## 1.3.0 - 2026-12-10
A new Prices tab with the market tree and item icons, locked tabs when the game is not running, and fixes for session time and route exits.
- New Prices tab: a market tree like the game's, item icons (cached on your PC), search, tier, enchantment and quality filters. Prices are read from the game's market window when you open it; the online Data Project is the fallback, with a badge showing the source. Internal test items without a name are hidden. The market compare was removed from Trade, which keeps the sales counter.
- When the game is not running only Today, History and Settings are usable; the other tabs are locked and also need a chosen or recognised character.
- Fixed: the session time on the Today banner no longer adds up old sessions that were never closed (it could show 58 hours).
- Fixed: route plan exits are shown only as NW, NE, SE or SW, taken from the exit position on the zone border.
## 1.2.0 - 2026-12-07
Market price compare in the Trade tab, a new look for every tab, and fixes for starting the program inside a running game.
- Trade has a new market compare: choose a category, tier, enchantment and quality, search by name and pick an item. It shows the city where it is cheapest to buy, the city where it sells highest, the profit per item after tax, an instant sale to a buy order, and a table of all cities (including the Black Market) with bars and the age of each price. Prices come from the Albion Data Project and are loaded only when you ask.
- Trade: sales whose mails were taken without opening are now counted from the silver you receive (item names are unknown for them). Open the mail in the game to also get the item, quantity and price.
- Today, Loot, PvP, Gathering, PvE, Fishing, RoutePlan and Settings got the Dashboard look: coloured banner with an icon, tiles with bars, headings with icons. New icons: skull, leaf, fish, compass and gear.
- The log panel is coloured: dim time, level badge, silver gains in green, spending in red, trades in gold, mail in violet, zone changes in blue.
- Starting the program inside a running game no longer saves your data as "Unknown": the character of your last login is used until the game confirms the name, and a hint is shown in the header. If it was a different character, the data is moved to the right one automatically.
- Data saved as "Unknown" is shown for the character you are viewing.

## 1.1.0 - 2026-12-06
Per-character statistics, backup and restore, a navigator-style route planner and a new look for the Dashboard and History.
- Every character has its own statistics. A new "Statistics of" box in the header chooses the current character, all characters, or one by name; all tabs follow it. Existing data is assigned to the right character automatically.
- New backup and restore (Settings, first card, and File menu): one file holds all statistics, history, prices and settings. Copy it to a new PC, choose it and press Restore to get everything back.
- RoutePlan now works like a navigator: routes use the real walking distance between the portals inside each zone, the route starts from the zone you are in and follows you, and after a wrong turn it is recalculated from where you are. Red and black zones on a route are listed as "not safe" in the planner and in the corner window. The last zone is remembered between program starts.
- Dashboard redesigned: banner with play time and silver, coloured tiles with icons and a bar against your best recent day, charts for fame and silver, coloured table.
- History redesigned in the same style: 30-day banner, tiles, gained/spent chart with hover, table with a net bar and the fame of each day.
- Gathering and Fishing history by day: click a day to see the resources or the fish of that day.
- Trade: sales are shown after the market tax (percent can be changed in the tab); market mails are read more reliably. Open (click) a market mail in the game before taking or deleting it.
- Price update: retries when the price server is busy and keeps the prices it got.
- Text size and transparency sliders rebuilt: visible bar, value in percent, text size applied on release.
- PvP: monster killers shown with readable names, expedition zones named.
- The Zones and Storage tabs were removed. "Minimize to tray" is off by default (your saved choice is kept).
- More robust: a damaged database file is moved aside instead of stopping the program; internal error handling and code comments were cleaned up.

## 1.0.0 - 2026-12-06
Major release: the program now covers most of what StatisticsAnalysisTool does, with only your own character's data.
- New Dashboard tab: today's fame, re-spec points, silver, might, favor, faction points (per city) and play time, each per hour, plus a table of the last days.
- New Zones tab: every zone you visit with the time spent, silver, fame and loot value, and a ranking of today's zones per hour.
- New Loot tab: everything you pick up, harvest or fish today (not only inside PvE runs) with prices, and items by day.
- New Trade tab: your market sales and purchases, read from the market mails you open in the game, with daily totals.
- New PvP tab: your deaths (who killed you, their guild, where) and your kills; you can write down what you lost.
- New Storage tab: what was in each bank tab or chest the last time you opened it, with the estimated value; rename or hide containers.
- Gathering, PvE, Fishing and RoutePlan are locked (greyed out) while the game is not running, with an orange status at the top.
- The window's X button now hides the program to the tray (when "Minimize to tray" is on); File > Exit and the tray menu Exit really quit.
- Sharp multi-size program icon, so the tray icon looks right.
- More robust: a damaged packet no longer stops the network reading, and the screen survives an internal error.
- The code was reorganized into smaller parts and all compiler and clippy warnings were fixed.
- The log notes the first time each kind of game message is seen ("Seen ..."), which helps to find changes after game updates.

## 0.18.0 - 2026-12-05
- New start-up splash screen: a small card with the logo, a bouncing mascot with orbiting coins, an animated progress bar with loading messages, and the version. It fills in about 3 seconds, fades out and turns into the main window (at your saved size and position). A click or Esc skips it.
- No splash when the program starts minimized to the tray (for example with Windows).

## 0.17.0 - 2026-12-05
- Fishing: with the Fishing tab open, a small always-on-top window appears in the top right corner (drag it where you like). It shows today's fish caught and fish that got away, and the latest 6 catches with time, fish name, amount and price. It closes when you leave the tab; a checkbox on the tab switches it off.

## 0.16.4 - 2026-12-05
- Fishing: a big "Fish caught today" counter, and a new "Fishing by day" table (last 30 days) with the number of fish caught, fish that got away and the estimated value for each day, so you can see tomorrow how many fish you caught today.

## 0.16.3 - 2026-12-05
- Fishing: market prices are now looked up automatically for every new kind of fish (needs internet), so the price and value columns fill in without pressing a button. A price you set by hand is never overwritten.

## 0.16.2 - 2026-12-05
- Fishing fix: the catch was lost because the game's in-between fishing messages were treated as the end of the cast. Fish are now recorded on the Fishing tab.

## 0.16.1 - 2026-12-05
- Diagnostics for fishing: the log now notes the first time each game message type is seen ("Seen Request 316: ..."). This helps find the right fishing messages if the game changed.

## 0.16.0 - 2026-12-05
- RoutePlan now guides you while you play. With the RoutePlan tab open, a small always-on-top window appears in the top right corner of the screen (you can drag it).
- It shows the exit direction to take next (for example SE) with an arrow, the next zone and the direction after it. When you enter the next zone of the route, it moves on to the next step by itself.
- If you go the wrong way, the small window turns red with "WRONG WAY!", plays a warning sound and shows a new route from the zone you are in.
- The program knows your current zone from the game traffic (the same passive reading as the silver tracking). The tab shows the current zone and has a "Start from my current zone" button.
- The small window can be switched off with a checkbox. It does not control the game: you still move the character yourself. Use the game in windowed or borderless mode so the small window stays visible.

## 0.15.0 - 2026-12-05
- New RoutePlan tab: pick the start and the destination (the royal cities and Brecilien as quick buttons, or search any open-world zone).
- The route is written out zone by zone with the exit direction, e.g. "Lymhurst -> (exit SW) -> Ferndell -> ...", split into stages at every royal city on the way. A button copies the text.
- Each zone shows its colour (blue, yellow, red, black). Three modes: safest, shortest, and "no red / black". A warning shows when the route crosses red or black zones.
- Planning only: the program never moves your character, you walk the route yourself.
- Zone map, connections and exit directions come from your game files (open world only, no Roads of Avalon or dungeons).

## 0.14.0 - 2026-12-05
- New Fishing tab. Just fish: every catch is recorded automatically with the fish name, amount and estimated price.
- Shows today's caught fish, fish that got away, the total value of the catch, and the day's silver balance (+ gained, - spent).
- Prices work as in the PvE tab: "Update prices" (optional, internet) or click a price to set your own.
- The silver tracking is not touched.

## 0.13.0 - 2026-12-05
- New PvE tab for dungeons, XP farming, the Mists of Avalon and similar runs.
- Press Start and give the run a name. Everything you pick up (items, resources, silver) is counted automatically until you press Stop and save.
- Estimated value of the loot: prices come from the market data (button "Update prices", optional, uses the internet) and you can correct any price by hand; your prices are remembered.
- If you get ganked: "I got ganked" lets you log the lost loot (defaults to the whole run's loot) and the lost gear. The program also notices when your character dies and reminds you.
- Finished runs are saved with frozen prices: duration, value, losses, net result and result per hour. You can open the details or delete a run.
- Item names are shown in English or Russian.
- A run that was not stopped continues after restarting the program.

## 0.12.1 - 2026-12-05
- Fixed: the About window was too small, the Close button was cut off. It is now larger, resizable and scrolls; Close stays visible.
- About window now lists the requirements and what to do before the first run.
- The program no longer needs the Microsoft Visual C++ Redistributable: nothing has to be installed on a clean Windows.

## 0.12.0 - 2026-12-05
- Automatic resource capture: hides, fiber, ore, wood and stone that you harvest or loot are added to the Gathering tab by themselves (marked "auto"). Switch on the Gathering tab.
- Only your own harvests and loot are counted. Several pickups of the same resource in a short time become one row.
- Manual entry still works. Silver tracking is not changed.
- The first time an unknown loot item appears, its number is written once to the log (helps to find out what else drops from animals).

## 0.11.3 - 2026-12-05
- Fixed log spam: "Game server detected" was written for every packet (thousands of lines) because the game uses two server addresses at once. Now it is logged once per region, and old spam lines are collapsed in the log panel.

## 0.11.2 - 2026-12-05
- Fixed: the launcher crashed right after pressing Launch (it must start in its own folder). Now it starts correctly, so the button stays inactive while it runs.

## 0.11.1 - 2026-12-05
- Launch button also stays inactive while the BattlEye starter (Albion-Online_BE.exe) is running, so there is no gap between launcher and game.

## 0.11.0 - 2026-12-05
- Only one copy of the program can run. Starting it again brings the running window to the front.
- New "Launch Albion Online" button in the header. It starts AlbionLauncher.exe (without Administrator rights).
- The button is inactive when the path is not set or wrong, or when the launcher or the game is already running.
- New Game section in Settings: edit the path to AlbionLauncher.exe or press Browse (opens the launcher folder and shows only AlbionLauncher.exe).

## 0.10.0 - 2026-12-04
- Renamed the program to **Albion Gobbler** (was Silver Gobbler). Your data and settings are kept.
- New Help menu: Changes log and About windows.
- About window with description, developer and version.
- Windows-style date and time in the bottom bar (uses your Windows regional format).
- First start uses the Windows display language (Russian, Latvian or English); your own choice is remembered.
- New Gathering tab: log hides, fiber, ore, wood and stone by tier, enchant and quantity, kept apart from the silver log. Own export.
- Remembers window size and position; "Reset window size" in the Window menu and Settings.
- Window menu: Always on top, Minimize to tray, Start with Windows.
- System tray icon with Show / Exit menu.
- Alerts for large silver changes: banner, sound and Windows notification, with your own threshold.
- Start with Windows uses a Task Scheduler task, so it can start as Administrator.

## 0.9 and earlier - development builds
- Data export to CSV, JSON, XML and Excel (.xlsx).
- Resizable blocks (log panel, sessions list, changes list), saved in settings.ini.
- Log lines from the log file shown at the bottom of the window.
- Menu bar with Languages (English, Russian, Latvian) and Themes (Dark, Light, 5 accent colors).
- Transparency (opacity) and text size settings.
- Settings stored in an INI file.
- Corner badge with player name and game server.
- Per-login sessions stored in SQLite; the main screen shows today only; 30-day history.
- Passive capture of Albion Online network traffic (needs Administrator, no login or password).
