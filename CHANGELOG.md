# Changelog

## 1.0.6-beta - 2026-12-30

- **No video memory used while the window is away.** Closing or minimizing to the tray now closes the window completely instead of hiding it, so the app gives back all of its video memory (about 20 MB) for games. Opening it from the tray, a hotkey or a second launch makes a fresh window on the page you left. Lighting, hotkeys and the tray keep working the whole time.
- **Minimizing to the taskbar frees it too.** The window closes behind a plain taskbar button that draws nothing; clicking that button brings the window back.
- **Memory on the Hardware page.** G.Skill modules only report their base part number, so the page no longer says a kit has no LEDs when it can't tell; it says the kit may have RGB and that memory lighting can't be controlled yet.

## 1.0.5-beta - 2026-12-27

- **ASUS wireless keyboards are detected.** A ROG keyboard such as the Strix Scope II 96 Wireless, connected through the ROG Omni receiver or over Bluetooth, is now found and driven through Windows Dynamic Lighting. It shows as "Keyboard on ROG Omni Receiver". The keyboard needs the Omni receiver firmware update from ASUS, and Armoury Crate should be closed. If Windows Dynamic Lighting is switched on for the keyboard, turn it off for that device in Settings so the app can take it.
- **Battery levels for wireless devices.** Wireless Logitech mice and keyboards (through a Lightspeed receiver or Bluetooth), wireless Razer mice and keyboards, and any Bluetooth device Windows knows the battery of, including the ROG keyboard over Bluetooth, now show their battery on the Devices page and next to the device in Lighting. The level is read about once a minute, it shows in your accent colour while charging, and the app warns you once when a device drops to 15%. A keyboard on the ROG Omni receiver doesn't report its battery to the app yet.

## 1.0.4-beta - 2026-12-27

- **Devices page spacing fixed.** The notes next to each zone's LED count ("hardware count", "max 240") stay on one line again; they were being squeezed to a letter or two per line, which made the cards very tall. Long Location lines now wrap inside the card instead of making it wider than the others, the LED count boxes are centred, and device cards get a little more room before another column is added. "1 LEDs" and "1 modes" now read "1 LED" and "1 mode".
- **Fixed a crash when installing an update.** Pressing Download & install right after the app found a new version could close the app.
- **The old browser cache is cleared.** Folders left in `%APPDATA%\SiR RGB Commander` by the earlier browser-based versions are now removed when the app starts. Profiles and settings are not touched.

## 1.0.3-beta - 2026-12-27

- **Settings in categories.** Settings now has a list of categories on the left (Devices, Network lights, Performance, Startup & window, Hotkeys, Updates, About) and shows one at a time, instead of every card at once.
- **Any accent colour works.** With a light accent such as white, the labels on selected buttons, the day buttons, badges, icons and switch knobs now turn dark so they stay readable. Gradients follow your accent colour instead of fading to purple, and they are smooth, with no bands.
- **Cleaner current-page highlight** in the sidebar: a plain pill with a small accent marker, instead of the gradient.
- **Layout fixes.** Long device names in Lighting > Apply to are shortened with "…" so the SYNC badges stay in line. The divider on profile cards no longer runs through the text. Device cards on the Devices page stay inside the window. The From and To times on Schedule are centred in their boxes. The hotkey list lines up, and the offset shadows under buttons, icons and cards are gone. The glow on the Games page fades smoothly.
- Updates no longer shows an older version number as "the latest version" when you run a newer build.

## 1.0.2-beta - 2026-12-27

- **Native window, no WebView2.** The whole interface has been rebuilt in Rust with egui 0.38.1, drawn through Direct3D 11 (with OpenGL as a fallback). There is no browser engine behind the window any more, so the Edge WebView2 Runtime is no longer needed, there are no extra msedgewebview2 processes, and the window takes less memory. All the pages, settings, profiles, previews, the tray menu and the global hotkeys work as before.
- Hidden in the tray, the app now uses close to no CPU for its window.
- The browser cache that the old window kept in `%APPDATA%\SiR RGB Commander` (about 10 MB) is removed once. Your profiles and settings are not touched.
- A second launch brings the open window to the front, and `--quit` closes a running copy.

## 1.0.1-beta - 2026-12-26

- **More devices** (not yet tested on real hardware): Corsair iCUE LINK System Hub, Corsair Hydro Platinum / Pro XT / Elite RGB coolers, Lian Li Uni Hub SL / AL / SL V2 / AL V2 / SL Infinity, Strimer L Connect and Galahad II Trinity, Thermaltake Riing / Riing Quad / Riing Trio, NZXT Kraken X42-X72 and M22, AMD Wraith Prism, ASRock Polychrome USB, and Nollie ARGB controllers. Their makers' apps are added to the list of programs that can get in the way.
- **Keyboards, mice, mousemats and headsets** (untested): Razer Chroma (186 models), SteelSeries Apex, Rival, Sensei, Aerox and QcK Prism, Wooting, Corsair keyboards, mice and MM700 (including Slipstream wireless), HyperX keyboards, Pulsefire mice and mats, Logitech G213, G815 / G813 per key, G203 LIGHTSYNC and G600, and Roccat Burst, Kone, Horde AIMO and Elo 7.1. Keyboards show as one strip of keys from left to right, so sweeping effects cross the board.
- **Windows Dynamic Lighting devices.** Any keyboard, mouse or light that supports Windows Dynamic Lighting (HID LampArray) is now picked up, even from makers the app has no driver for.
- **Network lights** (untested): WLED, WiZ, LIFX, Yeelight, Govee and Elgato Light Strip are found on your home network, and Philips Hue and Nanoleaf can be paired from Settings. This is off until you turn on **Settings > Hardware > Network lights**, so the lights in your room are only taken over when you want that. Lights that are not found automatically can be added by IP address. Yeelight and Govee need "LAN Control" turned on in their own apps.
- **Graphics cards** (untested): about 600 cards from MSI, ASUS, Gigabyte / AORUS, EVGA, Palit / Gainward, Colorful and PNY, on both NVIDIA and AMD, matched by their exact card IDs. NVIDIA cards are reached through the NVIDIA driver, so no extra software is needed. A card is only listed after its RGB chip answers. MSI Radeon cards keep the driver that was tested on an RX 6800 XT.
- **More headsets and peripherals** (untested): Razer Kraken 7.1 Chroma / V2 / Ultimate, Kraken V3 and V4 families, the Razer Chroma Addressable RGB Controller and Hanbo Chroma cooler, SteelSeries Arctis 5, Arctis Nova 3, Siberia 350, Apex M750 and the original Apex / Apex 350, Wooting boards on V1 firmware, Logitech G933 / G633 / G635 / G733 / G935, Corsair Void Pro, HyperX QuadCast S / DuoCast / QuadCast 2 S, Ducky Shine 7 / One 2 RGB and the Patriot Viper V550. Logitech Gaming Software is added to the programs that can get in the way.
- Wootility, Razer Synapse 4, Roccat Swarm, EVGA Precision X1, Palit ThunderMaster, Gainward EXPERTool, Colorful iGame Center and PNY VelocityX are added to the programs that can get in the way.
- **More graphics cards** (untested): Zotac (RTX 20, RTX 30 / 40 and RTX 50), Galax / KFA2, Sapphire Nitro+, Pure and Toxic, PowerColor Red Devil, Gigabyte / AORUS RTX 50 and RX 9000 cards (Gaming, Waterforce and AORUS Master layouts), Palit GTX 10, EVGA GTX 10 (Pascal and the FTW2 / FTW3 / K|NGP|N boards), PNY ARGB Epic-X, Colorful iGame RTX 20 and Manli, bringing the list to about 750 cards. Zotac RTX 30 / 40 and 50, Manli and Red Devil cards store every colour they are sent, so they change colour when the lighting settles instead of following fast effects.
- **Cooler Master devices** (untested, please report how they work): ARGB, Small ARGB, ARGB Gen 2 A1 / A1 V2 / A1 Mini and RGB LED controllers; MasterKeys Pro S / L, SK622, SK630, SK650, SK652, SK653, CK351, CK530, CK550, CK552, CK721, MK721 (also over the 2.4 GHz dongle), MK730 and MK750 keyboards; MM530, MM711, MM712, MM720 and MM730 mice and MP750 mats; Radeon RX 6000 / 6900 reference card lighting, GM27-FQS / GM34-CWQ monitors and the GD160 desk. The Hardware page warns when MasterPlus+ or MasterCTRL is running.

## 1.0.0-beta.1 - 2026-12-25

First beta. This is the build that was briefly published as alpha.11.

- **Updates are found again.** GitHub listed alpha.11 below alpha.6, so the update check missed it. The app now picks the highest version number itself, and releases are tagged so GitHub lists them in order.
- **New Segments effect.** Splits any zone into blocks of colour, for example half a fan red and half blue. Pick up to 8 colours, repeat the pattern (handy for several fans on one channel), shift it round, soften the edges or reverse it. Give a single zone its own effect from the Lighting page to split just that device.
- **Smooth GPU fades, back on the card's own animation.** Hardware tests on an MSI RX 6800 XT Gaming X Trio showed that the card changes colour instantly and a stream of colours never fades smoothly on it, while its built-in Fade In is perfectly smooth. Aurora, Fire, Ocean, Color Wave, moving Gradient and similar effects use Fade In again, between the effect's colours. The GPU Update rate on the Devices page now also sets how often colours are written.
- **GPU lighting is one colour.** The same tests showed the card's controller shows a single colour on all its LEDs in every mode, so it can't be split per LED.

## 1.0.0-alpha.6 - 2026-12-25

- **GPU effects fixed.** Aurora, Fire, Ocean, Color Wave, moving Gradient, Comet, Starfield, Ripples and Marquee were shown on the MSI GPU with its built-in two-colour "Fade In" animation, which could stay stuck on the first colour (for example green with Aurora). These effects now stream the real colours to the GPU, the same as every other device. Breathing, Spectrum / Rainbow, Strobe, Heartbeat and Emergency still use the GPU's matching built-in animations.

## 1.0.0-alpha.5 - 2026-12-25

- **Corsair Commander Core / Core XT flicker.** The last colours are now re-sent every 2 seconds instead of every 5 when nothing changes, so if another program briefly puts the controller back into its own lighting, it is corrected much sooner. Missing replies from the controller are written to the app log, which shows when another program is talking to it at the same time.
- **No rescan loops.** If a device keeps dropping off and coming back, the app stops rescanning after 3 times in 2 minutes instead of re-initialising every controller each time.
- **New devices** (untested, please report how they work):
  - Corsair Lighting Node Pro, Lighting Node Core, Commander Pro, LS100, LT100, 1000D Obsidian and SPEC OMEGA RGB. Set each channel's LED count on the Devices page.
  - NZXT Hue 2, Hue 2 Ambient, Smart Device V2, RGB & Fan Controller, RGB Controller, Kraken X3 and Kraken 2024, and NZXT motherboards. LED counts are read from the accessories plugged in.
  - Gigabyte and AORUS motherboards with RGB Fusion 2 USB, and the GC-USB adapter: board LEDs and both addressable headers.
  - ASUS ROG Strix LC III cooler, and more Logitech mice (G303, G Pro HERO, G900, newer G203).
- **Hardware page** now warns when NZXT CAM, Gigabyte RGB Fusion / Control Center, HWiNFO or Fan Control are running, and lists the new devices as supported.

## 1.0.0-alpha.4 - 2026-12-25

- **Effects keep their settings.** Each profile now remembers the settings of every effect you have used, for all synced zones and for each zone on its own. Switch to another effect and back, and your colours, speed and other settings are restored instead of reset. Reset still returns an effect to its defaults.
- **CPU Load colours by load %.** Instead of an unlabelled idle → busy colour list, CPU Load now has a low, medium and high colour, each with the load % it is shown at (20 %, 50 % and 85 % by default). Colours blend between those points. Custom CPU Load colours from earlier versions are kept.

## 1.0.0-alpha.3 - 2026-12-25

- **New Games page** in the sidebar. Each game or app gets a card with its own icon (read from its .exe), name, the profile it uses with a live preview of that profile, an on/off switch, and a glowing **Running** badge while it is open. **+ Add game** lists the apps that are open right now, with their icons and a search box; **Browse…** picks any .exe. A **Right now** panel shows which game is driving the lighting.
- **Gaming mode** moved to the Games page, with a live status: whether a fullscreen app is in front and the frame rate the lighting is using.
- **New Schedule page** in the sidebar: a 24-hour timeline showing when the schedule runs and the current time, the days of the week it runs on (new), Dim / Lights off / Profile choices as tiles, a brightness slider, a preview of the chosen profile, and when it next starts. **When you're away** (lights off when locked, display off or asleep) moved here.
- These settings were taken out of the Settings page. Existing game profiles and schedule settings carry over.

## 1.0.0-alpha.2 - 2026-12-25

### New

- **Game & app profiles** (Settings → Automation): pick an app (the list suggests what is running) and a profile. While that app runs, the app switches to the profile, and switches back when it closes, unless you changed profile yourself in the meantime.
- **Schedule** (Settings → Automation): every day between two times (past midnight works, e.g. 23:00 to 07:00), dim the lights to a set level, turn them off, or use a profile. A game profile still takes over while its game runs.
- **Gaming mode** (Settings → Performance, off by default): lowers the frame rate (to 20, 15, 10 or 5 fps) while a fullscreen or borderless game or video is in front, so lighting takes less CPU while you play.
- **Update rate per device** (Devices → each device): limit how often a device is updated (20, 10, 5 or 2 fps). Useful for the Creative AE-5, whose driver is slow: at 5 fps the whole app used about 5% of one core with animated effects on every device, against about 12% before.
- **Report a device…** (Hardware): saves the device list, then opens a GitHub issue form to attach it to.
- **No CPU use while the lights are off.** Effects used to keep being calculated 30 times a second with the lights off; now the app checks 4 times a second and stops audio and screen capture until the lights come back on.
- **Lights off when away** (Settings → Startup & window, off by default): the lights turn off while the PC is locked, the display is off or the PC sleeps, and come back when you return. The saved on/off setting isn't changed.
- **Reconnect automatically** (Settings → Hardware, on by default): when a supported device is plugged in or removed, or the PC wakes from sleep, the app rescans a few seconds later and re-applies the lighting, so Rescan is no longer needed. Windows tells the app about these events; nothing is polled.
- **Log file** at `%APPDATA%\SiR RGB Commander\app.log` with start-up, connected devices, driver errors, sleep/wake, rescans, update checks and crashes, to help diagnose problems (kept under 512 KB).
- The "update available" message now points to Settings → Updates.

## 1.0.0-alpha.1 - 2026-12-25

First public build, and the first one written in Rust. It replaces the private Electron 1.0 build with a native app that looks and works the same, and reads the same profiles and settings, so nothing needs to be set up again.

### New

- **Rebuilt in Rust (Tauri 2).** The interface is the same one, drawn by Windows' built-in WebView2 instead of a bundled Chromium. On the test PC it uses about 150 MB of memory in all (31 MB for the app and about 120 MB for WebView2) instead of about 430 MB for the Electron build, and the installer is about 3.5 MB.
- **Export device list.** Hardware → **Export device list…** saves a JSON file with every USB, HID and PCI device in the PC: vendor and product IDs, HID usage pages and interfaces, names, and whether SiR RGB Commander already supports and controls each one. Send it with a feature request so support for new hardware can be added. Serial numbers and the PC name are left out.
- **In-app updates.** Settings → **Updates** checks GitHub for a newer release a few seconds after start (it can be turned off), or on demand with **Check for updates**. **Download & install** fetches the installer, checks its size and SHA-512 against the release's `latest.yml`, and runs it. Alpha and beta releases are included.
- **Installer** with Start menu and optional desktop shortcuts, and an uninstaller in Windows' Apps list. Profiles and settings in `%APPDATA%\SiR RGB Commander` are kept on uninstall.

### Device support

- ASUS Aura USB motherboard controllers (RGB and addressable headers), including the ROG Strix B550-A and Z790-F.
- MSI Radeon graphics cards over AMD's display I2C (tested on the RX 6800 XT Gaming X Trio).
- Logitech HID++ 2.0 mice, wired and through Lightspeed/Unifying receivers (tested on the G502 HERO; G502 X Plus support is new and untested).
- Creative Sound BlasterX AE-5 (5 internal LEDs plus its addressable header).
- Thermaltake Toughpower iRGB PLUS / DPS G digital PSUs (12-LED fan ring), alongside SiR System Monitor reading the same PSU.
- HyperX Alloy MKW100 keyboard.
- ASUS ROG Strix Scope II 96 Wireless keyboard over its USB cable (new, untested).
- Corsair Commander Core and Commander Core XT (new, untested).

### Fixes compared to the Electron build

- The Thermaltake PSU is no longer sometimes missed at start while another app is reading its sensors: the app now asks again if the PSU was busy.
- The Creative AE-5 takes half the CPU it did. Each update keeps Creative's driver busy for about 4.5 ms of CPU time, and every frame used to be sent twice. It is now sent once, at most 20 times a second and only when its colours change, and sent again a second after the colours settle in case the card missed it. With an animated effect on every device, the app went from about 28% to about 12% of one CPU core on the test PC.
- A driver that fails no longer stops the others: each driver runs on its own thread and a failure in one is reported on the Hardware page.
