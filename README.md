<div align="center">
  <h1>SiR RGB Commander</h1>
  <p><strong>One app for all the RGB lighting in your PC, with its own built-in drivers.</strong></p>
  <p>
    <a href="https://github.com/KaMiKaZeE1221/SiR-RGB-Commander/releases"><img alt="Version 1.0.3-beta" src="https://img.shields.io/badge/version-1.0.3--beta-8b5cf6?style=for-the-badge"></a>
    <a href="#requirements"><img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&amp;logo=windows"></a>
    <a href="./LICENSE.txt"><img alt="GNU GPL v3" src="https://img.shields.io/badge/license-GPL--3.0-3DA639?style=for-the-badge"></a>
  </p>
  <p>
    <a href="https://github.com/KaMiKaZeE1221/SiR-RGB-Commander/releases">Download</a> ·
    <a href="./CHANGELOG.md">What's new</a> ·
    <a href="#supported-hardware">Supported hardware</a> ·
    <a href="#help-add-your-hardware">Help add your hardware</a> ·
    <a href="#screenshots">Screenshots</a>
  </p>
</div>

![SiR RGB Commander lighting page with the Rainbow profile](./Screenshots/lighting.png)

SiR RGB Commander is an open-source Windows app, written in Rust, that controls the motherboard, graphics card, mouse, keyboard, sound card and power supply lighting in a PC from one place. It talks to each device itself, through USB HID, AMD's display I2C and the Creative audio driver, so it needs no vendor software and no background services. The window is native too (drawn with egui through Direct3D 11), so there is no browser engine or WebView2 running behind it.

> **Beta.** This is an early public build. It has been tested on one PC (the devices marked *tested* below). Devices marked *untested* use drivers written from published protocol details and have not been tried on real hardware yet. Please report what works and what doesn't.

## At a glance

| | |
|---|---|
| **23 effects** | Static, Gradient, Segments, Breathing, Spectrum Cycle, Strobe, Rainbow Wave, Color Wave, Plasma, Aurora, Fire, Ocean, Starfield, Ripples, Comet, Marquee, Emergency, Heartbeat, Audio Spectrum, Beat Pulse, VU Meter, CPU Load and Screen Ambient. |
| **One span or per zone** | Run one effect across every device as a single continuous strip, or give any zone its own effect, or turn it off. |
| **Per-device control** | Software effects, the device's own hardware modes (speed, brightness, direction, colours), or leave it alone. Brightness, white balance, colour order and reverse for each device. Any zone can run its own effect, and Segments splits a zone into blocks of colour (for example half a fan red, half blue). |
| **Addressable headers** | Set the LED count of ARGB headers and RGB channels (motherboard, AE-5, Corsair, NZXT, Gigabyte, Cooler Master) to match the fans and strips plugged in. |
| **Profiles** | Create, duplicate, rename, reorder, import and export profiles, and switch with hotkeys or the tray menu. |
| **Audio and screen reactive** | Effects that follow system audio (any playback or recording device) or the colours on screen. |
| **Global hotkeys** | Ctrl+Alt+L lights on/off, Ctrl+Alt+Up/Down brightness, Ctrl+Alt+Left/Right or 1–9 for profiles. All can be changed. |
| **Games page** | Give each game or app its own profile, with its icon and a live preview; it switches when the game starts and back when it closes. |
| **Schedule page** | Dim the lights, turn them off or use a profile between two times on chosen days, shown on a 24-hour timeline. |
| **Lights off when away** | Lights go off while the PC is locked, the display is off or the PC sleeps. |
| **Gaming mode** | Lower frame rate while a fullscreen game or video is in front. |
| **Auto-reconnect** | Devices plugged in or removed, and wake from sleep, are picked up by themselves. |
| **Tray app** | Launch at sign-in, start minimized, close or minimize to tray, and choose what the lights do when the app quits. |
| **Hardware page** | Everything detected in the PC and whether its lighting can be controlled, plus a warning when other RGB software is running. |
| **Export device list** | Save a JSON file of every USB, HID and PCI device with its IDs, so support for new hardware can be added. |
| **In-app updates** | Checks GitHub for new releases and installs them from Settings. |
| **Light on resources** | About 150 MB of memory in all and a 3.5 MB installer, instead of about 430 MB for the earlier Electron build. No CPU while the lights are off, and an update-rate limit for slow devices. |

## Supported hardware

| Device | Connection | Status |
|---|---|---|
| ASUS Aura USB motherboards (ROG Strix B550-A Gaming) | USB HID | Tested |
| ASUS Aura USB motherboards (ROG Strix Z790-F Gaming WiFi and other Aura USB boards) | USB HID | Untested |
| MSI Radeon RX 6800 XT Gaming X Trio (one colour for all its LEDs; animated effects use the card's own smooth modes) | AMD display I2C | Tested |
| Logitech G502 HERO | USB HID (HID++ 2.0) | Tested |
| Logitech G502 X Plus and other HID++ 2.0 mice, wired or through Lightspeed/Unifying receivers | USB HID | Untested |
| Creative Sound BlasterX AE-5 / AE-5 Plus (onboard LEDs and ARGB header) | Creative audio driver | Tested |
| Thermaltake Toughpower iRGB PLUS 1050W Platinum (fan ring) | USB HID | Tested |
| HyperX Alloy MKW100 | USB HID | Tested |
| ASUS ROG Strix Scope II 96 Wireless (USB cable) | USB HID | Untested |
| Corsair Commander Core / Commander Core XT | USB HID | Works (tested by a user) |
| Corsair Lighting Node Pro, Lighting Node Core, Commander Pro, LS100, LT100, 1000D, SPEC OMEGA | USB HID | Untested |
| NZXT Hue 2, Hue 2 Ambient, Smart Device V2, RGB & Fan Controller, RGB Controller, Kraken X3 / 2024, NZXT motherboards | USB HID | Untested |
| Gigabyte / AORUS motherboards with RGB Fusion 2 USB (IT8297, IT5702, IT5711, IT8950) and the GC-USB adapter: board LEDs and both ARGB headers | USB HID | Untested |
| ASUS ROG Strix LC III cooler, ASUS Aura addressable controllers | USB HID | Untested |
| Corsair iCUE LINK System Hub (QX / LX / RX fans, H-series and TITAN AIOs, XC7 / XD5 / XD6 / XG3 / XG7 water cooling, 5000T / 9000D cases) | USB HID | Untested |
| Corsair Hydro H100i / H115i Platinum (SE), H60i / H100i / H115i / H150i Pro XT, H100i / H115i / H150i Elite RGB | USB HID | Untested |
| Lian Li Uni Hub SL, AL, SL V2, AL V2, SL Infinity; Strimer L Connect; Galahad II Trinity / Trinity Performance | USB HID | Untested |
| Thermaltake Riing, Riing Quad and Riing Trio fan controllers | USB HID | Untested |
| NZXT Kraken X42 / X52 / X62 / X72 and M22 | USB HID | Untested |
| AMD Wraith Prism | USB HID | Untested |
| ASRock Polychrome USB motherboards and the DeskMini LED strip | USB HID | Untested |
| Cooler Master Small ARGB controller | USB HID | Untested |
| Nollie 1 / 8 / 16 / 32-channel ARGB controllers and Prism8 | USB HID | Untested |
| Razer Chroma keyboards, mice, mousemats, headsets, keypads and accessories (186 models, wired or USB) | USB HID | Untested |
| Any device that supports Windows Dynamic Lighting (HID LampArray) | USB HID | Untested |
| SteelSeries Apex keyboards, Rival / Sensei / Aerox mice (wired and wireless), QcK Prism mousemats | USB HID | Untested |
| Wooting One, Two, Two HE, 60HE, 80HE, UwU | USB HID | Untested |
| Corsair K55 Pro to K100 keyboards, Katar / Dark Core SE / Ironclaw / M55 / M65 Ultra / M75 / Scimitar Elite mice, MM700 mousemats, Slipstream receivers | USB HID | Untested |
| HyperX Alloy Origins / 60 / 65 / Core, Alloy Elite 2, Origins 2 65, Eve 1800, Pulsefire Surge / FPS Pro / Core / Raid / Haste / Dart, Fury Ultra and Pulsefire Mat | USB HID | Untested |
| Logitech G213, G815, G813 (per key), G203 LIGHTSYNC, G600 | USB HID | Untested |
| Roccat Burst Core / Pro / Pro Air, Kone Pro / Pro Air / AIMO / XTD, Horde AIMO, Elo 7.1 | USB HID | Untested |
| Razer Kraken 7.1 Chroma / V2 / Ultimate, Kraken V3 / V3 X / V3 HyperSense, Kraken Kitty V2 Pro / Black Edition V2, Kraken V4 and Kitty V3 Pro (wired and wireless) | USB HID | Untested |
| Razer Chroma Addressable RGB Controller (6 channels) and Hanbo Chroma cooler | USB HID | Untested |
| SteelSeries Arctis 5, Arctis Nova 3 and Siberia 350 headsets; Apex M750, Apex (OG) / Fnatic and Apex 350 keyboards | USB HID | Untested |
| Wooting One / Two on V1 (legacy) firmware | USB HID | Untested |
| Logitech G933, G633, G635, G733 and G935 headsets | USB HID | Untested |
| Corsair Void Pro (USB and wireless) headsets | USB HID | Untested |
| HyperX QuadCast S, DuoCast and QuadCast 2 S microphones | USB HID | Untested |
| Ducky Shine 7, One 2 RGB and One 2 RGB TKL keyboards | USB HID | Untested |
| Patriot Viper V550 mouse | USB HID | Untested |
| WLED, WiZ, LIFX, Yeelight, Govee (LAN API) and Elgato Light Strip, found on the home network | Network | Untested |
| Philips Hue (through the bridge) and Nanoleaf, after pairing in Settings | Network | Untested |
| About 750 graphics cards: MSI (GeForce and other Radeon models), ASUS ROG Strix / TUF, Gigabyte / AORUS (RGB Fusion, Fusion 2 and RTX 50 / RX 9000 Fusion 2), EVGA (GTX 10, RTX 20 and 30), Palit / Gainward, Colorful iGame, PNY (including ARGB Epic-X), Zotac (RTX 20 to 50), Galax / KFA2, Sapphire Nitro+ / Pure / Toxic, PowerColor Red Devil and Manli, matched by exact card ID | GPU I2C (NVIDIA NVAPI / AMD ADL) | Untested |
| Cooler Master ARGB controller, Small ARGB controller, ARGB Gen 2 A1 / A1 V2 / A1 Mini, RGB LED controller | USB HID | Untested |
| Cooler Master keyboards: MasterKeys Pro S / Pro L, SK622, SK630, SK650, SK652, SK653, CK351, CK530 (V2), CK550 V1 / V2, CK552, CK721 (LINE), MK721, MK730, MK750 (keys driven as columns) | USB HID, CK721 / MK721 also over their 2.4 GHz dongle | Untested |
| Cooler Master MM530, MM711, MM712, MM720, MM730 mice and MP750 mouse mats | USB HID | Untested |
| Cooler Master lighting on AMD Radeon RX 6000 / 6900 reference cards, GM27-FQS / GM34-CWQ ARGB monitors, GD160 ARGB gaming desk | USB HID | Untested |

RAM, CPU coolers and fans wired to a motherboard header are lit through that header. The Hardware page lists everything else it finds and says plainly when a device has RGB that can't be controlled from software yet.

## Help add your hardware

If a device isn't supported yet:

1. Open **Hardware** and press **Report a device…**.
2. Save the device list when asked. A GitHub issue form opens: fill in the make and model and drag the saved file into it.

(**Export device list…** saves the same file without opening GitHub, or use the [issue form](https://github.com/KaMiKaZeE1221/SiR-RGB-Commander/issues/new?template=device-support.yml) directly.)

The file lists each device's vendor and product IDs, HID usage pages and interfaces, and names, plus your OS, motherboard, graphics card and memory models. It does **not** include serial numbers or your PC's name. It's plain JSON, so you can read it before sending.

## Screenshots

**Lighting.** Live previews of every device, the zones an effect applies to, and the effect library.

![Lighting](./Screenshots/lighting.png)

**Devices.** How each device is driven, brightness, white balance, colour order and LED counts.

![Devices](./Screenshots/devices.png)

**Profiles.** Each profile stores effects, per-device modes and brightness.

![Profiles](./Screenshots/profiles.png)

**Hardware.** Everything detected in the PC, and whether its lighting can be controlled.

![Hardware](./Screenshots/hardware.png)

**Settings.** Startup, tray, performance, hotkeys and updates.

![Settings](./Screenshots/settings.png)

**Games.** Each game gets its own profile, icon and live preview; gaming mode lowers the frame rate while you play.

![Games](./Screenshots/games.png)

**Schedule.** Dim, turn off or change the lighting by time of day, and when you step away.

![Schedule](./Screenshots/schedule.png)

## Requirements

- 64-bit Windows 10 or 11.
- For the AE-5: Creative's AE-5 driver. For MSI Radeon cards: the AMD Adrenalin driver.

## Install and update

Download `SiR-RGB-Commander-Setup-<version>.exe` from [Releases](https://github.com/KaMiKaZeE1221/SiR-RGB-Commander/releases) and run it. Later versions can be installed from **Settings → Updates**: the app reads the release's `latest.yml`, downloads the installer, checks its size and SHA-512, and runs it.

Profiles and settings are kept in `%APPDATA%\SiR RGB Commander\config.json` (with a support log in `app.log`), and are left in place when the app is uninstalled. Close other RGB apps (Armoury Crate, iCUE, G HUB, SignalRGB and the like) or turn off their lighting control, or they will fight over the same devices.

## Build from source

You need Rust (stable, MSVC toolchain) and, for the installer, NSIS 3.

```powershell
cd rust
cargo build --release
```

The app is `rust\target\release\sir-rgb-commander.exe`. To build the installer and `latest.yml` into `V<version>\`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

### Code layout

| Path | What it is |
|---|---|
| `rust/src/main.rs` | App start, the actions the window calls (`ipc`), tray menu, hotkeys, login item and updates |
| `rust/src/ui/` | The native window (egui 0.38): one file per page, plus the theme and widgets in `theme.rs` |
| `rust/src/platform.rs` | Single instance (a second launch shows the open window; `--quit` closes it) |
| `rust/src/engine.rs` | Render loop: applies profiles, runs effects, sends frames to devices |
| `rust/src/effects.rs` | The effect library |
| `rust/src/device.rs` | The device model and a host thread for each driver |
| `rust/src/drivers/` | Built-in drivers, one file per device family, listed in `drivers/mod.rs` |
| `rust/src/hardware.rs` | Hardware inventory, conflicting-app check and the device list export |
| `rust/src/audio.rs`, `screen.rs` | WASAPI audio capture and analysis, screen colour sampling |
| `rust/src/store.rs` | Settings and profiles |
| `rust/src/apps.rs` | Open apps, exe names and icons for the Games page |
| `rust/src/automation.rs`, `events.rs` | Game profiles, schedule and gaming mode checks; lock, display, sleep and device-change notifications |
| `rust/src/applog.rs` | Support log |
| `rust/src/updater.rs` | GitHub release check, download and SHA-512 verification |
| `rust/vendor/eframe/` | eframe 0.38.1 with a Direct3D 11 renderer added (see `VENDORED.md`) |
| `installer/`, `scripts/` | NSIS installer and the build script that writes `latest.yml` |
| `src/` | The earlier Electron build (1.0), kept for reference |

To add a driver, add a file under `rust/src/drivers/` with a `detect(ctx) -> Vec<Detected>` function that returns devices implementing the `Device` trait, and list it in `DRIVERS` in `drivers/mod.rs`.

## License

GNU General Public License v3.0. See [LICENSE.txt](./LICENSE.txt).
