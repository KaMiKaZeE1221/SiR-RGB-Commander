//! System hardware inventory + RGB capability assessment for the "Hardware" page,
//! the "other RGB apps running" check, and the device list export.

use crate::drivers::hidden_command;
use serde_json::{json, Value};

const PS: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$o=[ordered]@{}
$o.board = Get-CimInstance Win32_BaseBoard | Select-Object Manufacturer,Product
$o.bios = Get-CimInstance Win32_BIOS | Select-Object SMBIOSBIOSVersion
$o.cpu = Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors
$o.gpu = @(Get-CimInstance Win32_VideoController | Select-Object Name,PNPDeviceID,DriverVersion)
$o.ram = @(Get-CimInstance Win32_PhysicalMemory | Select-Object Manufacturer,PartNumber,Capacity,DeviceLocator,ConfiguredClockSpeed)
$o.disk = @(Get-CimInstance Win32_DiskDrive | Select-Object Model,Size,InterfaceType)
$o.sound = @(Get-CimInstance Win32_SoundDevice | Select-Object Name,PNPDeviceID)
$o.os = (Get-CimInstance Win32_OperatingSystem).Caption
$usb=@()
Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match '^USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}\\' } | ForEach-Object {
  $d = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_BusReportedDeviceDesc).Data
  $usb += [pscustomobject]@{ id=$_.InstanceId; name=$_.FriendlyName; desc=$d; cls=$_.Class }
}
$o.usb=$usb
$o.pci=@(Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match '^PCI\\' } | ForEach-Object { [pscustomobject]@{ id=$_.InstanceId; name=$_.FriendlyName; cls=$_.Class } })
$o.procs=@(Get-Process | Select-Object -ExpandProperty Name -Unique)
$o | ConvertTo-Json -Depth 4 -Compress
"#;

/// Known USB devices: VID:PID -> description, RGB support status and an optional note.
const USB_DB: &[(&str, &str, &str, &str)] = &[
    ("2516:0051", "AMD Wraith Prism", "driver", ""),
    ("0CF2:A100", "Lian Li Uni Hub - SL", "driver", "Close L-Connect first."),
    ("0CF2:A101", "Lian Li Uni Hub - AL", "driver", "Close L-Connect first."),
    ("0CF2:A102", "Lian Li Uni Hub - SL Infinity", "driver", "Close L-Connect first."),
    ("0CF2:A103", "Lian Li Uni Hub - SL V2", "driver", "Close L-Connect first."),
    ("0CF2:A104", "Lian Li Uni Hub - AL V2", "driver", "Close L-Connect first."),
    ("0CF2:A105", "Lian Li Uni Hub - SL V2 v0.5", "driver", "Close L-Connect first."),
    ("0CF2:A200", "Lian Li Strimer L Connect", "driver", "Close L-Connect first."),
    ("0416:7373", "Lian Li Galahad II Trinity", "driver", "Close L-Connect first."),
    ("0416:7371", "Lian Li Galahad II Trinity Performance", "driver", "Close L-Connect first."),
    ("264A:1FA5", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FA6", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FA7", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FA8", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FA9", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAA", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAB", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAC", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAD", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAE", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FAF", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB0", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB1", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB2", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB3", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB4", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:1FB5", "Thermaltake Riing controller", "driver", "Close TT RGB Plus first."),
    ("264A:2260", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2261", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2262", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2263", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2264", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2265", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2266", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2267", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2268", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2269", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226A", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226B", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226C", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226D", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226E", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:226F", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2270", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:232B", "Thermaltake Riing Quad controller", "driver", "Close TT RGB Plus first."),
    ("264A:2135", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2136", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2137", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2138", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2139", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213A", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213B", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213C", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213D", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213E", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:213F", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2141", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2142", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2143", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2144", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("264A:2145", "Thermaltake Riing Trio controller", "driver", "Close TT RGB Plus first."),
    ("1E71:170E", "NZXT Kraken X42/X52/X62/X72", "driver", "Close NZXT CAM first."),
    ("1E71:1715", "NZXT Kraken M22", "driver", "Close NZXT CAM first."),
    ("1B1C:0C18", "Corsair Hydro H100i Platinum", "driver", "Close iCUE first."),
    ("1B1C:0C19", "Corsair Hydro H100i Platinum SE", "driver", "Close iCUE first."),
    ("1B1C:0C17", "Corsair Hydro H115i Platinum", "driver", "Close iCUE first."),
    ("1B1C:0C29", "Corsair Hydro H60i Pro XT", "driver", "Close iCUE first."),
    ("1B1C:0C20", "Corsair Hydro H100i Pro XT", "driver", "Close iCUE first."),
    ("1B1C:0C2D", "Corsair Hydro H100i Pro XT v2", "driver", "Close iCUE first."),
    ("1B1C:0C21", "Corsair Hydro H115i Pro XT", "driver", "Close iCUE first."),
    ("1B1C:0C22", "Corsair Hydro H150i Pro XT", "driver", "Close iCUE first."),
    ("1B1C:0C35", "Corsair Hydro H100i Elite RGB", "driver", "Close iCUE first."),
    ("1B1C:0C36", "Corsair Hydro H115i Elite RGB", "driver", "Close iCUE first."),
    ("1B1C:0C37", "Corsair Hydro H150i Elite RGB", "driver", "Close iCUE first."),
    ("1B1C:0C40", "Corsair Hydro H100i Elite RGB (white)", "driver", "Close iCUE first."),
    ("1B1C:0C41", "Corsair Hydro H150i Elite RGB (white)", "driver", "Close iCUE first."),
    ("1B1C:0C3F", "Corsair iCUE LINK System Hub", "driver", "Close iCUE first."),
    ("26CE:01A2", "ASRock Polychrome USB (motherboard)", "driver", ""),
    ("26CE:01A6", "ASRock DeskMini Addressable LED Strip", "driver", ""),
    ("2516:1000", "Cooler Master Small ARGB controller", "driver", "Close MasterPlus first."),
    ("3061:4714", "Nollie 32CH ARGB controller", "driver", ""),
    ("3061:4716", "Nollie 16CH ARGB controller", "driver", ""),
    ("16D2:1F01", "Nollie 8CH ARGB controller", "driver", ""),
    ("16D2:1F11", "Nollie 1CH ARGB controller", "driver", ""),
    ("16D2:1616", "Nollie 28 12 ARGB controller", "driver", ""),
    ("16D2:1617", "Nollie 28 L1 ARGB controller", "driver", ""),
    ("16D2:1618", "Nollie 28 L2 ARGB controller", "driver", ""),
    ("16D5:4714", "Nollie 32CH ARGB controller", "driver", ""),
    ("16D5:4716", "Nollie 16CH ARGB controller", "driver", ""),
    ("16D5:1F01", "Nollie 8CH ARGB controller", "driver", ""),
    ("16D5:1F11", "Nollie 1CH ARGB controller", "driver", ""),
    ("16D5:2A32", "Nollie 32CH ARGB controller", "driver", ""),
    ("16D5:2A16", "Nollie 16CH ARGB controller", "driver", ""),
    ("16D5:2A08", "Nollie 8CH ARGB controller", "driver", ""),
    ("16D5:2A01", "Nollie 1CH ARGB controller", "driver", ""),
    ("16D5:2C08", "Prism8 ARGB controller", "driver", ""),
    ("0B05:1939", "ASUS Aura LED controller (motherboard)", "driver", ""),
    ("046D:C08B", "Logitech G502 HERO", "driver", ""),
    ("03F0:0B8F", "HyperX Alloy MKW100 keyboard", "driver", ""),
    ("264A:2329", "Thermaltake Toughpower iRGB PLUS (PSU USB link)", "driver", ""),
    ("0B05:19AF", "ASUS Aura LED controller (motherboard)", "driver", ""),
    ("0B05:1AA6", "ASUS Aura LED controller (motherboard)", "driver", ""),
    ("0B05:1BED", "ASUS Aura LED controller (motherboard)", "driver", ""),
    ("0B05:18F3", "ASUS Aura LED controller (motherboard)", "driver", ""),
    ("0B05:1AAE", "ASUS ROG Strix Scope II 96 Wireless (USB cable)", "driver", ""),
    ("0B05:1ACE", "ASUS ROG Omni receiver", "unsupported", "Lighting over the 2.4 GHz receiver is not supported yet; connect the keyboard with its USB cable."),
    ("046D:C095", "Logitech G502 X PLUS", "driver", ""),
    ("046D:C547", "Logitech LIGHTSPEED receiver", "driver", ""),
    ("046D:C539", "Logitech LIGHTSPEED receiver", "driver", ""),
    ("1B1C:0C2A", "Corsair Commander Core XT", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C1C", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C0B", "Corsair Lighting Node Pro", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C1A", "Corsair Lighting Node Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C10", "Corsair Commander Pro", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C1E", "Corsair LS100 Lighting Kit", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C23", "Corsair LT100", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:1D00", "Corsair 1000D Obsidian", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:1D04", "Corsair SPEC OMEGA RGB", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C32", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C1D", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C3C", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C3D", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1B1C:0C3E", "Corsair Commander Core", "driver", "Close iCUE first: only one program can drive it."),
    ("1E71:2001", "NZXT Hue 2", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2002", "NZXT Hue 2 Ambient", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2005", "NZXT Hue 2 Motherboard", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:200B", "NZXT Hue 2 Motherboard", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2006", "NZXT Smart Device V2", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:200D", "NZXT Smart Device V2", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:200F", "NZXT Smart Device V2", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2007", "NZXT Kraken X3", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2014", "NZXT Kraken X3 RGB", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:3012", "NZXT Kraken 2024 Elite RGB", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:3014", "NZXT Kraken 2024 Plus", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2009", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2010", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:200E", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2011", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2019", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2020", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:201F", "NZXT RGB & Fan Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2022", "NZXT RGB & Fan Controller 2024", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:201B", "NZXT B650E Motherboard", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2012", "NZXT RGB Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("1E71:2021", "NZXT RGB Controller", "driver", "Close NZXT CAM first: only one program can drive it."),
    ("048D:8297", "Gigabyte RGB Fusion 2 (IT8297)", "driver", "Close RGB Fusion / GIGABYTE Control Center first."),
    ("048D:8950", "Gigabyte RGB Fusion 2 (IT8950)", "driver", "Close RGB Fusion / GIGABYTE Control Center first."),
    ("048D:5702", "Gigabyte RGB Fusion 2 (IT5702)", "driver", "Close RGB Fusion / GIGABYTE Control Center first."),
    ("048D:5711", "Gigabyte RGB Fusion 2 (IT5711)", "driver", "Close RGB Fusion / GIGABYTE Control Center first."),
    ("0414:A100", "Gigabyte GC-USB RGB adapter", "driver", "Close RGB Fusion / GIGABYTE Control Center first."),
    ("0B05:1867", "ASUS Aura addressable controller", "driver", ""),
    ("0B05:1872", "ASUS Aura addressable controller", "driver", ""),
    ("0B05:18A3", "ASUS Aura addressable controller", "driver", ""),
    ("0B05:18A5", "ASUS Aura addressable controller", "driver", ""),
    ("0B05:1B29", "ASUS ROG Strix LC III cooler", "driver", ""),
    ("046D:C08D", "Logitech G502 LIGHTSPEED (wired)", "driver", "Close G HUB first."),
    ("046D:C332", "Logitech G502 Proteus Spectrum", "driver", "Close G HUB first."),
    ("046D:C08F", "Logitech G403 HERO", "driver", "Close G HUB first."),
    ("046D:C082", "Logitech G403 Wireless (wired)", "driver", "Close G HUB first."),
    ("046D:C083", "Logitech G403 Prodigy", "driver", "Close G HUB first."),
    ("046D:C087", "Logitech G703 (wired)", "driver", "Close G HUB first."),
    ("046D:C090", "Logitech G703 HERO (wired)", "driver", "Close G HUB first."),
    ("046D:C086", "Logitech G903 (wired)", "driver", "Close G HUB first."),
    ("046D:C091", "Logitech G903 HERO (wired)", "driver", "Close G HUB first."),
    ("046D:C084", "Logitech G203 Prodigy", "driver", "Close G HUB first."),
    ("046D:C092", "Logitech G203 LIGHTSYNC", "driver", "Close G HUB first."),
    ("046D:C09D", "Logitech G203 LIGHTSYNC", "driver", "Close G HUB first."),
    ("046D:C085", "Logitech G Pro Gaming Mouse", "driver", "Close G HUB first."),
    ("046D:C08C", "Logitech G Pro HERO", "driver", "Close G HUB first."),
    ("046D:C088", "Logitech G Pro Wireless (wired)", "driver", "Close G HUB first."),
    ("046D:C098", "Logitech G502 X LIGHTSPEED (wired)", "driver", "Close G HUB first."),
    ("046D:C099", "Logitech G502 X (wired)", "driver", "Close G HUB first."),
    ("046D:C080", "Logitech G303 Daedalus Apex", "driver", "Close G HUB first."),
    ("046D:C081", "Logitech G900 (wired)", "driver", "Close G HUB first."),
    ("20D6:4002", "PowerA Spectra Enhanced Wired Controller", "unsupported", "LED modes are switched with the button on the back of the controller; no software interface."),
    ("046D:085C", "Logitech C922 Pro Stream Webcam", "none", ""),
    ("07CA:3510", "AVerMedia AM310 USB Microphone", "none", ""),
    ("046D:C214", "Logitech Attack 3 joystick", "none", ""),
    ("045E:02FF", "Xbox controller adapter", "none", ""),
    ("1058:25A2", "WD Elements USB drive", "none", ""),
];
const IGNORE_VID: &[&str] = &["05E3", "0A05", "174C", "8087", "1D6B", "0BDA", "2109"];

const CONFLICT_APPS: &[(&str, &str)] = &[
    ("ArmouryCrate.Service", "Armoury Crate"), ("LightingService", "ASUS Aura (LightingService)"), ("lghub_agent", "Logitech G HUB"), ("lghub", "Logitech G HUB"),
    ("SteelSeriesGG", "SteelSeries GG"), ("iCUE", "Corsair iCUE"), ("SignalRgb", "SignalRGB"), ("MysticLight", "MSI Mystic Light"), ("MSI.CentralServer", "MSI Center"),
    ("L-Connect 3", "Lian Li L-Connect 3"), ("L-Connect", "Lian Li L-Connect"), ("MasterPlus", "Cooler Master MasterPlus"), ("Polychrome RGB", "ASRock Polychrome RGB"), ("RzSynapse", "Razer Synapse"), ("NGenuity2", "HyperX NGENUITY"), ("Creative.App", "Creative App"), ("TTRGBPlus", "Thermaltake TT RGB Plus"), ("OpenRGB", "OpenRGB"), ("NZXT CAM", "NZXT CAM"), ("RGBFusion", "Gigabyte RGB Fusion"), ("GCC", "GIGABYTE Control Center"), ("HWiNFO64", "HWiNFO (can disturb Corsair controllers while it polls them)"), ("FanControl", "Fan Control (can disturb Corsair controllers while it polls them)"),
];

fn run_ps() -> Result<Value, String> {
    let out = hidden_command("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", PS]).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(text.trim()).map_err(|_| "Could not read hardware info".to_string())
}

fn arr(v: &Value) -> Vec<Value> { match v { Value::Null => vec![], Value::Array(a) => a.clone(), x => vec![x.clone()] } }
fn s(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), x => x.to_string() } }
fn gb(v: &Value) -> i64 { (v.as_f64().unwrap_or(0.0) / 1073741824.0).round() as i64 }

fn ram_has_rgb(part: &str) -> bool {
    let p = part.to_uppercase();
    if ["TZR", "TRZ", "TRIDENT", "ROYAL", "NEO"].iter().any(|k| p.contains(k)) { return true; }
    if ["CMW", "CMH", "CMG", "CMT", "CMN"].iter().any(|k| p.starts_with(k)) { return true; } // Corsair Vengeance RGB / Dominator
    if p.starts_with("KF") && (p.ends_with('A') || p.contains("AK")) { return true; } // Kingston Fury Beast RGB
    false
}

fn vid_pid(id: &str) -> Option<(String, String)> {
    let u = id.to_uppercase();
    let v = u.find("VID_")?; let p = u.find("PID_")?;
    Some((u.get(v + 4..v + 8)?.to_string(), u.get(p + 4..p + 8)?.to_string()))
}

fn zones_text(c: &Value) -> String {
    c["zones"].as_array().map(|z| z.iter().map(|z| format!("{} ({} LEDs)", s(&z["name"]), z["count"])).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

pub fn scan(controllers: &Value) -> Value {
    let raw = match run_ps() { Ok(r) => r, Err(e) => return json!({ "error": e, "items": [], "conflicts": [] }) };
    let ctls = controllers.as_array().cloned().unwrap_or_default();
    let find = |f: &dyn Fn(&Value) -> bool| ctls.iter().find(|c| f(c)).cloned();
    let mut items = vec![];

    let board = &raw["board"];
    let mb = find(&|c| c["type"] == "Motherboard");
    items.push(json!({ "category": "Motherboard", "name": format!("{} {}", s(&board["Manufacturer"]), s(&board["Product"])).trim(), "detail": format!("BIOS {}", if raw["bios"]["SMBIOSBIOSVersion"].is_null() { "?".into() } else { s(&raw["bios"]["SMBIOSBIOSVersion"]) }),
        "rgb": if mb.is_some() { "controlled" } else { "unknown" }, "note": mb.as_ref().map(|c| format!("Built-in driver: {}", zones_text(c))).unwrap_or("No supported controller found".into()) }));

    if !raw["cpu"].is_null() {
        let c = &raw["cpu"];
        items.push(json!({ "category": "CPU", "name": s(&c["Name"]).trim(), "detail": format!("{} cores / {} threads", s(&c["NumberOfCores"]), s(&c["NumberOfLogicalProcessors"])), "rgb": "none", "note": "CPU cooler lighting (if any) is wired to a motherboard RGB header." }));
    }
    for g in arr(&raw["gpu"]) {
        let ctl = find(&|c| c["type"] == "GPU");
        items.push(json!({ "category": "Graphics", "name": s(&g["Name"]), "detail": format!("Driver {}", s(&g["DriverVersion"])), "rgb": if ctl.is_some() { "controlled" } else { "unknown" },
            "note": ctl.map(|c| format!("Built-in driver: \"{}\" ({} LEDs, {} modes)", s(&c["name"]), c["ledCount"], c["modes"].as_array().map(|m| m.len()).unwrap_or(0))).unwrap_or("No RGB controller detected for this card".into()) }));
    }
    for m in arr(&raw["ram"]) {
        let rgb = ram_has_rgb(&s(&m["PartNumber"]));
        let ctl = find(&|c| c["type"] == "DRAM");
        items.push(json!({ "category": "Memory", "name": format!("{} {}", s(&m["Manufacturer"]), s(&m["PartNumber"]).trim()), "detail": format!("{} GB · {} · {} MT/s", gb(&m["Capacity"]), s(&m["DeviceLocator"]), s(&m["ConfiguredClockSpeed"])),
            "rgb": if ctl.is_some() { "controlled" } else if rgb { "unknown" } else { "none" },
            "note": if ctl.is_some() { "Built-in driver" } else if rgb { "This part number suggests RGB, but there is no built-in driver for it yet." } else { "This kit has no LEDs (e.g. G.Skill Ripjaws V uses a plain heatspreader)." } }));
    }
    for snd in arr(&raw["sound"]) {
        let name = s(&snd["Name"]);
        let up = name.to_uppercase();
        if up.contains("AE-5") || up.contains("SOUND BLASTER") || up.contains("SOUNDBLASTER") {
            let ctl = find(&|c| { let n = s(&c["name"]); n.contains("AE-5") || n.contains("SoundBlaster") });
            items.push(json!({ "category": "Sound card", "name": name, "detail": "PCIe", "rgb": if ctl.is_some() { "controlled" } else { "unknown" }, "note": ctl.map(|c| format!("Built-in driver: {}", zones_text(&c))).unwrap_or("No supported controller found".into()) }));
        } else if !["VIRTUAL", "SONAR", "STREAMING", "USB AUDIO"].iter().any(|k| up.contains(k)) {
            items.push(json!({ "category": "Audio", "name": name, "detail": "", "rgb": "none", "note": "" }));
        }
    }
    for d in arr(&raw["disk"]) { items.push(json!({ "category": "Storage", "name": s(&d["Model"]), "detail": format!("{} GB · {}", gb(&d["Size"]), s(&d["InterfaceType"])), "rgb": "none", "note": "" })); }

    let mut seen = std::collections::HashSet::new();
    for u in arr(&raw["usb"]) {
        let id = s(&u["id"]);
        let Some((v, p)) = vid_pid(&id) else { continue };
        let vp = format!("{v}:{p}");
        if IGNORE_VID.contains(&v.as_str()) || !seen.insert(vp.clone()) { continue; }
        let known = USB_DB.iter().find(|k| k.0 == vp);
        let tag = format!("VID_{v}&PID_{p}");
        let ctl = find(&|c| s(&c["location"]).to_uppercase().contains(&tag));
        let rgb = if ctl.is_some() { "controlled" } else { match known { Some(k) if k.2 == "driver" => "unknown", Some(k) => k.2, None => "unknown" } };
        let note = if let Some(c) = &ctl { format!("Built-in driver: \"{}\"", s(&c["name"])) } else { match known { Some(k) if !k.3.is_empty() => k.3.to_string(), Some(k) if k.2 == "none" => String::new(), _ => "No built-in driver for this device".into() } };
        let desc = s(&u["desc"]);
        let name = known.map(|k| k.1.to_string()).unwrap_or(if desc.is_empty() { s(&u["name"]) } else { desc });
        items.push(json!({ "category": if vp == "264A:2329" { "Power supply" } else { "USB device" }, "name": name, "detail": format!("USB {vp}"), "rgb": rgb, "note": note }));
    }
    let procs: Vec<String> = arr(&raw["procs"]).iter().map(s).collect();
    let mut conflicts: Vec<String> = vec![];
    for (p, n) in CONFLICT_APPS { if procs.iter().any(|x| x == p) && !conflicts.iter().any(|c| c == n) { conflicts.push(n.to_string()); } }
    json!({ "os": raw["os"], "items": items, "conflicts": conflicts })
}

/// Names of other RGB apps that are running (they may fight over the same devices).
pub fn conflicts() -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    let mut names = std::collections::HashSet::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return vec![]; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                let n = String::from_utf16_lossy(&e.szExeFile[..len]);
                names.insert(n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(&n).to_string());
                if Process32NextW(snap, &mut e) == 0 { break; }
            }
        }
        CloseHandle(snap);
    }
    let mut out: Vec<String> = vec![];
    for (p, n) in CONFLICT_APPS { if names.contains(*p) && !out.iter().any(|c| c == n) { out.push(n.to_string()); } }
    out
}

// ------------------------------------------------------------------ device list export
const EXPORT_PS: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$o=[ordered]@{}
$o.os = (Get-CimInstance Win32_OperatingSystem).Caption + ' ' + (Get-CimInstance Win32_OperatingSystem).Version
$b = Get-CimInstance Win32_BaseBoard
$o.board = "$($b.Manufacturer) $($b.Product)"
$o.gpu = @(Get-CimInstance Win32_VideoController | ForEach-Object { [pscustomobject]@{ name=$_.Name; id=$_.PNPDeviceID } })
$o.ram = @(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { [pscustomobject]@{ maker=$_.Manufacturer; part=("$($_.PartNumber)").Trim() } })
$o.pnp = @(Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match '^(USB|HID|PCI)\\' } | ForEach-Object {
  $d = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_BusReportedDeviceDesc).Data
  [pscustomobject]@{ id=$_.InstanceId; name=$_.FriendlyName; desc=$d; cls=$_.Class }
})
$o | ConvertTo-Json -Depth 4 -Compress
"#;

/// Keeps the bus and hardware ids of a PnP instance id and drops the instance part, which
/// can hold a device serial number (USB\VID_046D&PID_C08B\<serial> -> USB\VID_046D&PID_C08B).
fn hardware_id(id: &str) -> String { id.split('\\').take(2).collect::<Vec<_>>().join("\\") }

/// Everything needed to add support for a device: HID interfaces (vendor/product ids, usage pages,
/// interface numbers, names), USB/HID/PCI hardware ids, and what the built-in drivers found.
/// No serial numbers or personal data are included.
pub fn export(hid: &hidapi::HidApi, controllers: &Value, status: &Value) -> Value {
    let raw = hidden_command("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", EXPORT_PS]).output().ok()
        .and_then(|o| serde_json::from_str::<Value>(String::from_utf8_lossy(&o.stdout).trim()).ok()).unwrap_or(json!({}));
    let mut hids: Vec<Value> = hid.device_list().map(|d| json!({
        "vid": format!("{:04X}", d.vendor_id()), "pid": format!("{:04X}", d.product_id()),
        "usagePage": format!("0x{:04X}", d.usage_page()), "usage": format!("0x{:04X}", d.usage()), "interface": d.interface_number(),
        "manufacturer": d.manufacturer_string().unwrap_or(""), "product": d.product_string().unwrap_or(""), "release": format!("{:04X}", d.release_number()),
        "bus": format!("{:?}", d.bus_type()),
    })).collect();
    hids.sort_by(|a, b| (s(&a["vid"]), s(&a["pid"]), a["interface"].as_i64(), s(&a["usagePage"])).cmp(&(s(&b["vid"]), s(&b["pid"]), b["interface"].as_i64(), s(&b["usagePage"]))));
    hids.dedup();
    let ctl_tags: Vec<String> = controllers.as_array().map(|a| a.iter().map(|c| s(&c["location"]).to_uppercase()).collect()).unwrap_or_default();
    let mut usb = vec![]; let mut pci = vec![]; let mut seen = std::collections::HashSet::new();
    for d in arr(&raw["pnp"]) {
        let hw = hardware_id(&s(&d["id"]));
        if !seen.insert(hw.clone()) { continue; }
        let desc = s(&d["desc"]);
        let mut e = json!({ "hardwareId": hw, "name": s(&d["name"]), "class": s(&d["cls"]) });
        if !desc.is_empty() { e["busName"] = json!(desc); }
        if hw.starts_with("PCI\\") { pci.push(e); continue; }
        if let Some((v, p)) = vid_pid(&hw) {
            let tag = format!("VID_{v}&PID_{p}");
            e["vid"] = json!(v); e["pid"] = json!(p);
            e["supported"] = json!(ctl_tags.iter().any(|t| t.contains(&tag)) || USB_DB.iter().any(|k| k.0 == format!("{v}:{p}") && k.2 == "driver"));
            e["controlled"] = json!(ctl_tags.iter().any(|t| t.contains(&tag)));
        }
        usb.push(e);
    }
    let gpus: Vec<Value> = arr(&raw["gpu"]).iter().map(|g| json!({ "name": s(&g["name"]), "hardwareId": hardware_id(&s(&g["id"])) })).collect();
    json!({
        "app": "SiR RGB Commander", "version": env!("CARGO_PKG_VERSION"), "format": 1,
        "exportedAt": chrono_now(),
        "system": { "os": raw["os"], "motherboard": raw["board"], "gpus": gpus, "memory": raw["ram"] },
        "controllers": controllers.as_array().map(|a| a.iter().map(|c| json!({
            "name": c["name"], "vendor": c["vendor"], "type": c["type"], "description": c["description"], "location": c["location"], "version": c["version"],
            "zones": c["zones"].as_array().map(|z| z.iter().map(|z| json!({ "name": z["name"], "leds": z["physical"], "min": z["min"], "max": z["max"] })).collect::<Vec<_>>()),
            "modes": c["modes"].as_array().map(|m| m.iter().map(|m| m["name"].clone()).collect::<Vec<_>>()),
        })).collect::<Vec<_>>()).unwrap_or_default(),
        "driverErrors": status["errors"],
        "hidInterfaces": hids,
        "usbAndHidDevices": usb,
        "pciDevices": pci,
    })
}

/// Current UTC time as ISO-8601 (no extra crate needed).
pub fn chrono_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}
