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
    ("1532:0241", "Razer BlackWidow 2019", "driver", "Close Razer Synapse first."),
    ("1532:0203", "Razer BlackWidow Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0211", "Razer Blackwidow Chroma Overwatch", "driver", "Close Razer Synapse first."),
    ("1532:0209", "Razer BlackWidow Chroma Tournament Edition", "driver", "Close Razer Synapse first."),
    ("1532:0221", "Razer BlackWidow Chroma V2", "driver", "Close Razer Synapse first."),
    ("1532:0228", "Razer BlackWidow Elite", "driver", "Close Razer Synapse first."),
    ("1532:024E", "Razer Blackwidow V3", "driver", "Close Razer Synapse first."),
    ("1532:025A", "Razer BlackWidow V3 Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:025C", "Razer BlackWidow V3 Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0A24", "Razer BlackWidow V3 TKL", "driver", "Close Razer Synapse first."),
    ("1532:0258", "Razer BlackWidow V3 Mini (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0271", "Razer BlackWidow V3 Mini (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:02B3", "Razer Blackwidow V4 Pro 75% (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:02B4", "Razer Blackwidow V4 Pro 75% (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:02A5", "Razer Blackwidow V4 75% (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0293", "Razer Blackwidow V4 X", "driver", "Close Razer Synapse first."),
    ("1532:02D7", "Razer Blackwidow V4 TKL (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:02D5", "Razer Blackwidow V4 TKL (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:02D4", "Razer Blackwidow V4 Low Profile TKL (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:02D2", "Razer Blackwidow V4 Low Profile TKL (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0216", "Razer BlackWidow X Chroma", "driver", "Close Razer Synapse first."),
    ("1532:021A", "Razer BlackWidow X Chroma Tournament Edition", "driver", "Close Razer Synapse first."),
    ("1532:022A", "Razer Cynosa Chroma", "driver", "Close Razer Synapse first."),
    ("1532:025E", "Razer Cynosa v2", "driver", "Close Razer Synapse first."),
    ("1532:023F", "Razer Cynosa Lite", "driver", "Close Razer Synapse first."),
    ("1532:021E", "Razer Ornata Chroma", "driver", "Close Razer Synapse first."),
    ("1532:025D", "Razer Ornata Chroma V2", "driver", "Close Razer Synapse first."),
    ("1532:028F", "Razer Ornata V3", "driver", "Close Razer Synapse first."),
    ("1532:02A1", "Razer Ornata V3 rev2", "driver", "Close Razer Synapse first."),
    ("1532:02A3", "Razer Ornata V3 TKL", "driver", "Close Razer Synapse first."),
    ("1532:0294", "Razer Ornata V3 X", "driver", "Close Razer Synapse first."),
    ("1532:02A2", "Razer Ornata V3 X Rev2", "driver", "Close Razer Synapse first."),
    ("1532:0204", "Razer DeathStalker Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0295", "Razer Deathstalker V2", "driver", "Close Razer Synapse first."),
    ("1532:0298", "Razer DeathStalker V2 Pro TKL (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0296", "Razer DeathStalker V2 Pro TKL (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0290", "Razer DeathStalker V2 Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0292", "Razer DeathStalker V2 Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0227", "Razer Huntsman", "driver", "Close Razer Synapse first."),
    ("1532:0226", "Razer Huntsman Elite", "driver", "Close Razer Synapse first."),
    ("1532:0266", "Razer Huntsman V2 Analog", "driver", "Close Razer Synapse first."),
    ("1532:0257", "Razer Huntsman Mini", "driver", "Close Razer Synapse first."),
    ("1532:0282", "Razer Huntsman Mini Analog", "driver", "Close Razer Synapse first."),
    ("1532:0243", "Razer Huntsman Tournament Edition", "driver", "Close Razer Synapse first."),
    ("1532:026B", "Razer Huntsman V2 TKL", "driver", "Close Razer Synapse first."),
    ("1532:026C", "Razer Huntsman V2", "driver", "Close Razer Synapse first."),
    ("1532:02A6", "Razer Huntsman V3 Pro", "driver", "Close Razer Synapse first."),
    ("1532:02A7", "Razer Huntsman V3 Pro TKL White", "driver", "Close Razer Synapse first."),
    ("1532:02E4", "Razer Huntsman V3 HE Magnetic Mini", "driver", "Close Razer Synapse first."),
    ("1532:020F", "Razer Blade (2016)", "driver", "Close Razer Synapse first."),
    ("1532:0224", "Razer Blade (Late 2016)", "driver", "Close Razer Synapse first."),
    ("1532:0233", "Razer Blade 15 (2018 Advanced)", "driver", "Close Razer Synapse first."),
    ("1532:023B", "Razer Blade 15 (2018 Base)", "driver", "Close Razer Synapse first."),
    ("1532:0240", "Razer Blade 15 (2018 Mercury)", "driver", "Close Razer Synapse first."),
    ("1532:023A", "Razer Blade 15 (2019 Advanced)", "driver", "Close Razer Synapse first."),
    ("1532:0246", "Razer Blade 15 (2019 Base)", "driver", "Close Razer Synapse first."),
    ("1532:0245", "Razer Blade 15 (2019 Mercury)", "driver", "Close Razer Synapse first."),
    ("1532:024D", "Razer Blade 15 (2019 Studio)", "driver", "Close Razer Synapse first."),
    ("1532:0253", "Razer Blade 15 (2020 Advanced)", "driver", "Close Razer Synapse first."),
    ("1532:0255", "Razer Blade 15 (2020 Base)", "driver", "Close Razer Synapse first."),
    ("1532:0268", "Razer Blade (Late 2020)", "driver", "Close Razer Synapse first."),
    ("1532:026D", "Razer Blade 15 (2021 Advanced)", "driver", "Close Razer Synapse first."),
    ("1532:026F", "Razer Blade 15 (2021 Base)", "driver", "Close Razer Synapse first."),
    ("1532:027A", "Razer Blade 15 (2021 Base)", "driver", "Close Razer Synapse first."),
    ("1532:0276", "Razer Blade 15 (Late 2021 Advanced)", "driver", "Close Razer Synapse first."),
    ("1532:0270", "Razer Blade 14 (2021)", "driver", "Close Razer Synapse first."),
    ("1532:028C", "Razer Blade 14 (2022)", "driver", "Close Razer Synapse first."),
    ("1532:029D", "Razer Blade 14 (2023)", "driver", "Close Razer Synapse first."),
    ("1532:028A", "Razer Blade 15 (2022)", "driver", "Close Razer Synapse first."),
    ("1532:026A", "Razer Book 13 (2020)", "driver", "Close Razer Synapse first."),
    ("1532:0210", "Razer Blade Pro (2016)", "driver", "Close Razer Synapse first."),
    ("1532:0225", "Razer Blade Pro (2017)", "driver", "Close Razer Synapse first."),
    ("1532:022F", "Razer Blade Pro (2017 FullHD)", "driver", "Close Razer Synapse first."),
    ("1532:0234", "Razer Blade Pro (2019)", "driver", "Close Razer Synapse first."),
    ("1532:024C", "Razer Blade Pro (Late 2019)", "driver", "Close Razer Synapse first."),
    ("1532:0256", "Razer Blade Pro 17 (2020)", "driver", "Close Razer Synapse first."),
    ("1532:0279", "Razer Blade Pro 17 (2021)", "driver", "Close Razer Synapse first."),
    ("1532:0205", "Razer Blade Stealth (2016)", "driver", "Close Razer Synapse first."),
    ("1532:0220", "Razer Blade Stealth (Late 2016)", "driver", "Close Razer Synapse first."),
    ("1532:022D", "Razer Blade Stealth (2017)", "driver", "Close Razer Synapse first."),
    ("1532:0232", "Razer Blade Stealth (Late 2017)", "driver", "Close Razer Synapse first."),
    ("1532:0239", "Razer Blade Stealth (2019)", "driver", "Close Razer Synapse first."),
    ("1532:024A", "Razer Blade Stealth (Late 2019)", "driver", "Close Razer Synapse first."),
    ("1532:0252", "Razer Blade Stealth (2020)", "driver", "Close Razer Synapse first."),
    ("1532:0259", "Razer Blade Stealth (Late 2020)", "driver", "Close Razer Synapse first."),
    ("1532:006A", "Razer Abyssus Elite DVa Edition", "driver", "Close Razer Synapse first."),
    ("1532:006B", "Razer Abyssus Essential", "driver", "Close Razer Synapse first."),
    ("1532:0064", "Razer Basilisk", "driver", "Close Razer Synapse first."),
    ("1532:0065", "Razer Basilisk Essential", "driver", "Close Razer Synapse first."),
    ("1532:0086", "Razer Basilisk Ultimate", "driver", "Close Razer Synapse first."),
    ("1532:0088", "Razer Basilisk Ultimate (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0085", "Razer Basilisk V2", "driver", "Close Razer Synapse first."),
    ("1532:0099", "Razer Basilisk V3", "driver", "Close Razer Synapse first."),
    ("1532:00CB", "Razer Basilisk V3 35K", "driver", "Close Razer Synapse first."),
    ("1532:00AA", "Razer Basilisk V3 Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00AB", "Razer Basilisk V3 Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00CC", "Razer Basilisk V3 Pro 35K (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00CD", "Razer Basilisk V3 Pro 35K (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00D6", "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00D7", "Razer Basilisk V3 Pro 35K Phantom Green Edition (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00B9", "Razer Basilisk V3 X HyperSpeed", "driver", "Close Razer Synapse first."),
    ("1532:00E2", "Razer Basilisk V4 Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00E3", "Razer Basilisk V4 Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00A3", "Razer Cobra", "driver", "Close Razer Synapse first."),
    ("1532:00AF", "Razer Cobra Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00B0", "Razer Cobra Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0043", "Razer DeathAdder Chroma", "driver", "Close Razer Synapse first."),
    ("1532:005C", "Razer DeathAdder Elite", "driver", "Close Razer Synapse first."),
    ("1532:006E", "Razer DeathAdder Essential", "driver", "Close Razer Synapse first."),
    ("1532:0098", "Razer DeathAdder Essential V2", "driver", "Close Razer Synapse first."),
    ("1532:0071", "Razer DeathAdder Essential (White Edition)", "driver", "Close Razer Synapse first."),
    ("1532:0084", "Razer DeathAdder V2", "driver", "Close Razer Synapse first."),
    ("1532:008C", "Razer DeathAdder V2 Mini", "driver", "Close Razer Synapse first."),
    ("1532:007C", "Razer DeathAdder V2 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:007D", "Razer DeathAdder V2 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:004C", "Razer Diamondback Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0059", "Razer Lancehead 2017 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:005A", "Razer Lancehead 2017 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0070", "Razer Lancehead 2019 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:006F", "Razer Lancehead 2019 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0060", "Razer Lancehead Tournament Edition", "driver", "Close Razer Synapse first."),
    ("1532:0532", "Razer Leviathan V2", "driver", "Close Razer Synapse first."),
    ("1532:054A", "Razer Leviathan V2 X", "driver", "Close Razer Synapse first."),
    ("1532:0024", "Razer Mamba 2012 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0025", "Razer Mamba 2012 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0044", "Razer Mamba 2015 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0045", "Razer Mamba (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0073", "Razer Mamba 2018 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0072", "Razer Mamba 2018 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:006C", "Razer Mamba Elite", "driver", "Close Razer Synapse first."),
    ("1532:0046", "Razer Mamba Tournament Edition", "driver", "Close Razer Synapse first."),
    ("1532:0069", "Razer Mamba Hyperflux (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0053", "Razer Naga Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0093", "Razer Naga Classic", "driver", "Close Razer Synapse first."),
    ("1532:0050", "Razer Naga Hex V2", "driver", "Close Razer Synapse first."),
    ("1532:008D", "Razer Naga Left Handed", "driver", "Close Razer Synapse first."),
    ("1532:0067", "Razer Naga Trinity", "driver", "Close Razer Synapse first."),
    ("1532:008F", "Razer Naga Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0090", "Razer Naga Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00A7", "Razer Naga Pro V2 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00A8", "Razer Naga Pro V2 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:00E7", "Razer Naga Pro V3 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:00E8", "Razer Naga Pro V3 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0091", "Razer Viper 8kHz", "driver", "Close Razer Synapse first."),
    ("1532:008A", "Razer Viper Mini", "driver", "Close Razer Synapse first."),
    ("1532:007A", "Razer Viper Ultimate (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:007B", "Razer Viper Ultimate (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0078", "Razer Viper", "driver", "Close Razer Synapse first."),
    ("1532:003E", "Razer Naga Epic Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0207", "Razer Orbweaver Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0208", "Razer Tartarus Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0244", "Razer Tartarus Pro", "driver", "Close Razer Synapse first."),
    ("1532:022B", "Razer Tartarus V2", "driver", "Close Razer Synapse first."),
    ("1532:0C00", "Razer Firefly", "driver", "Close Razer Synapse first."),
    ("1532:0068", "Razer Firefly Hyperflux", "driver", "Close Razer Synapse first."),
    ("1532:0C04", "Razer Firefly V2", "driver", "Close Razer Synapse first."),
    ("1532:0C08", "Razer Firefly V2 Pro", "driver", "Close Razer Synapse first."),
    ("1532:0C01", "Razer Goliathus", "driver", "Close Razer Synapse first."),
    ("1532:0C06", "Razer Goliathus Chroma 3XL", "driver", "Close Razer Synapse first."),
    ("1532:0C02", "Razer Goliathus Extended", "driver", "Close Razer Synapse first."),
    ("1532:0C05", "Razer Strider Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F19", "Razer Kraken Kitty Edition", "driver", "Close Razer Synapse first."),
    ("1532:0F03", "Razer Tiamat 7.1 V2", "driver", "Close Razer Synapse first."),
    ("1532:0215", "Razer Core", "driver", "Close Razer Synapse first."),
    ("1532:0F1A", "Razer Core X", "driver", "Close Razer Synapse first."),
    ("1532:0F07", "Razer Chroma Mug Holder", "driver", "Close Razer Synapse first."),
    ("1532:0F09", "Razer Chroma HDK", "driver", "Close Razer Synapse first."),
    ("1532:0F0E", "Razer Chroma PC Case Lighting Kit", "driver", "Close Razer Synapse first."),
    ("1532:0F08", "Razer Base Station Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F1D", "Razer Mouse Bungee V3 Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F20", "Razer Base Station V2 Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F0D", "Razer Laptop Stand Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F2B", "Razer Laptop Stand Chroma V2", "driver", "Close Razer Synapse first."),
    ("1532:007E", "Razer Mouse Dock Chroma", "driver", "Close Razer Synapse first."),
    ("1532:00F1", "Razer Mouse Dock V2 Pro", "driver", "Close Razer Synapse first."),
    ("1532:00A4", "Razer Mouse Dock Pro", "driver", "Close Razer Synapse first."),
    ("1532:0518", "Razer Nommo Pro", "driver", "Close Razer Synapse first."),
    ("1532:0517", "Razer Nommo Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F26", "Razer Charging Pad Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F13", "Lian Li O11 Dynamic - Razer Edition", "driver", "Close Razer Synapse first."),
    ("1532:0F28", "Razer Raptor 27 (165 Hz)", "driver", "Close Razer Synapse first."),
    ("1532:0F1B", "Razer Seiren Emote", "driver", "Close Razer Synapse first."),
    ("1532:0F21", "Razer Thunderbolt 4 Dock Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F52", "Razer Thunderbolt 5 Dock Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0504", "Razer Kraken 7.1 Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0510", "Razer Kraken 7.1 V2", "driver", "Close Razer Synapse first."),
    ("1532:0527", "Razer Kraken Ultimate", "driver", "Close Razer Synapse first."),
    ("1532:0560", "Razer Kraken Kitty Black Edition V2", "driver", "Close Razer Synapse first."),
    ("1532:0533", "Razer Kraken V3 HyperSense", "driver", "Close Razer Synapse first."),
    ("1532:0537", "Razer Kraken V3 X", "driver", "Close Razer Synapse first."),
    ("1532:0549", "Razer Kraken V3", "driver", "Close Razer Synapse first."),
    ("1532:0554", "Razer Kraken Kitty V2 Pro", "driver", "Close Razer Synapse first."),
    ("1532:056B", "Razer Kraken V4 (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:056C", "Razer Kraken V4 (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0587", "Razer Kraken Kitty V3 Pro (Wired)", "driver", "Close Razer Synapse first."),
    ("1532:0588", "Razer Kraken Kitty V3 Pro (Wireless)", "driver", "Close Razer Synapse first."),
    ("1532:0F35", "Razer Hanbo Chroma", "driver", "Close Razer Synapse first."),
    ("1532:0F1F", "Razer Chroma Addressable RGB Controller", "driver", "Close Razer Synapse first."),
    ("1038:0616", "SteelSeries Apex M750", "driver", "Close SteelSeries GG first."),
    ("1038:1202", "SteelSeries Apex (OG) / Apex Fnatic", "driver", "Close SteelSeries GG first."),
    ("1038:1206", "SteelSeries Apex 350", "driver", "Close SteelSeries GG first."),
    ("1038:1229", "SteelSeries Siberia 350", "driver", "Close SteelSeries GG first."),
    ("1038:1250", "SteelSeries Arctis 5", "driver", "Close SteelSeries GG first."),
    ("1038:12AA", "SteelSeries Arctis 5", "driver", "Close SteelSeries GG first."),
    ("1038:12EC", "SteelSeries Arctis Nova 3", "driver", "Close SteelSeries GG first."),
    ("03EB:FF01", "Wooting One (Legacy)", "driver", "Close Wootility first."),
    ("03EB:FF02", "Wooting Two (Legacy)", "driver", "Close Wootility first."),
    ("046D:0A5B", "Logitech G933", "driver", "Close G HUB first."),
    ("046D:0A5C", "Logitech G633", "driver", "Close G HUB first."),
    ("046D:0A89", "Logitech G635", "driver", "Close G HUB first."),
    ("046D:0AB5", "Logitech G733", "driver", "Close G HUB first."),
    ("046D:0AFE", "Logitech G733", "driver", "Close G HUB first."),
    ("046D:0B1F", "Logitech G733", "driver", "Close G HUB first."),
    ("046D:0A87", "Logitech G935", "driver", "Close G HUB first."),
    ("1B1C:0A14", "Corsair Void Pro Wireless", "driver", "Close iCUE first."),
    ("1B1C:0A1A", "Corsair Void Pro Wireless", "driver", "Close iCUE first."),
    ("1B1C:0A17", "Corsair Void Pro USB", "driver", "Close iCUE first."),
    ("1B1C:0A1D", "Corsair Void Pro USB", "driver", "Close iCUE first."),
    ("0951:171F", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0F8B", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:068C", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0294", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:028C", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:048C", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0D8B", "HyperX QuadCast S", "driver", "Close HyperX NGENUITY first."),
    ("03F0:098C", "HyperX DuoCast", "driver", "Close HyperX NGENUITY first."),
    ("03F0:02B5", "HyperX QuadCast 2 S", "driver", "Close HyperX NGENUITY first."),
    ("04D9:0348", "Ducky Shine 7 / One 2 RGB", "driver", ""),
    ("04D9:0356", "Ducky One 2 RGB TKL", "driver", ""),
    ("0C45:7E18", "Patriot Viper V550", "driver", ""),
    ("1038:161C", "SteelSeries Apex 5", "driver", "Close SteelSeries GG first."),
    ("1038:1612", "SteelSeries Apex 7", "driver", "Close SteelSeries GG first."),
    ("1038:1618", "SteelSeries Apex 7 TKL", "driver", "Close SteelSeries GG first."),
    ("1038:1634", "SteelSeries Apex 9 TKL", "driver", "Close SteelSeries GG first."),
    ("1038:1620", "SteelSeries Apex 9 Mini", "driver", "Close SteelSeries GG first."),
    ("1038:1610", "SteelSeries Apex Pro", "driver", "Close SteelSeries GG first."),
    ("1038:1614", "SteelSeries Apex Pro TKL", "driver", "Close SteelSeries GG first."),
    ("1038:1628", "SteelSeries Apex Pro TKL 2023", "driver", "Close SteelSeries GG first."),
    ("1038:1630", "SteelSeries Apex Pro TKL 2023 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1632", "SteelSeries Apex Pro TKL 2023 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1642", "SteelSeries Apex Pro TKL Gen 3", "driver", "Close SteelSeries GG first."),
    ("1038:1644", "SteelSeries Apex Pro TKL Gen 3 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1646", "SteelSeries Apex Pro TKL Gen 3 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1640", "SteelSeries Apex Pro 3", "driver", "Close SteelSeries GG first."),
    ("1038:161A", "SteelSeries Apex 3", "driver", "Close SteelSeries GG first."),
    ("1038:1622", "SteelSeries Apex 3 TKL", "driver", "Close SteelSeries GG first."),
    ("1038:1702", "SteelSeries Rival 100", "driver", "Close SteelSeries GG first."),
    ("1038:170C", "SteelSeries Rival 100 DotA 2 Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1814", "SteelSeries Rival 105", "driver", "Close SteelSeries GG first."),
    ("1038:1816", "SteelSeries Rival 106", "driver", "Close SteelSeries GG first."),
    ("1038:1729", "SteelSeries Rival 110", "driver", "Close SteelSeries GG first."),
    ("1038:1710", "SteelSeries Rival 300", "driver", "Close SteelSeries GG first."),
    ("1038:1714", "Acer Predator Gaming Mouse (Rival 300)", "driver", "Close SteelSeries GG first."),
    ("1038:1394", "SteelSeries Rival 300 CS:GO Fade Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1716", "SteelSeries Rival 300 CS:GO Fade Edition", "driver", "Close SteelSeries GG first."),
    ("1038:171A", "SteelSeries Rival 300 CS:GO Hyperbeast Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1392", "SteelSeries Rival 300 Dota 2 Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1718", "SteelSeries Rival 300 HP Omen Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1720", "SteelSeries Rival 310", "driver", "Close SteelSeries GG first."),
    ("1038:171E", "SteelSeries Rival 310 CS:GO Howl Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1736", "SteelSeries Rival 310 PUBG Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1832", "SteelSeries Sensei TEN", "driver", "Close SteelSeries GG first."),
    ("1038:1834", "SteelSeries Sensei TEN CS:GO Neon Rider Edition", "driver", "Close SteelSeries GG first."),
    ("1038:1722", "SteelSeries Sensei 310", "driver", "Close SteelSeries GG first."),
    ("1038:1724", "SteelSeries Rival 600", "driver", "Close SteelSeries GG first."),
    ("1038:172E", "SteelSeries Rival 600 Dota 2 Edition", "driver", "Close SteelSeries GG first."),
    ("1038:172B", "SteelSeries Rival 650", "driver", "Close SteelSeries GG first."),
    ("1038:1726", "SteelSeries Rival 650 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1700", "SteelSeries Rival 700", "driver", "Close SteelSeries GG first."),
    ("1038:1730", "SteelSeries Rival 710", "driver", "Close SteelSeries GG first."),
    ("1038:1824", "SteelSeries Rival 3", "driver", "Close SteelSeries GG first."),
    ("1038:184C", "SteelSeries Rival 3", "driver", "Close SteelSeries GG first."),
    ("1038:1830", "SteelSeries Rival 3 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:183C", "SteelSeries Rival 5", "driver", "Close SteelSeries GG first."),
    ("1038:1836", "SteelSeries Aerox 3", "driver", "Close SteelSeries GG first."),
    ("1038:1850", "SteelSeries Aerox 5", "driver", "Close SteelSeries GG first."),
    ("1038:1838", "SteelSeries Aerox 3 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:183A", "SteelSeries Aerox 3 Wireless (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:1878", "SteelSeries Aerox 3 CS2 Dragon Lore Edition Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:187A", "SteelSeries Aerox 3 CS2 Dragon Lore Edition (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:1890", "SteelSeries Aerox 3 Wireless Gen 2", "driver", "Close SteelSeries GG first."),
    ("1038:1852", "SteelSeries Aerox 5 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1854", "SteelSeries Aerox 5 Wireless (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:185C", "SteelSeries Aerox 5 Destiny 2 Edition Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:185E", "SteelSeries Aerox 5 Destiny 2 Edition (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:1860", "SteelSeries Aerox 5 Diablo IV Edition Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:1862", "SteelSeries Aerox 5 Diablo IV Edition (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:1858", "SteelSeries Aerox 9 Wireless", "driver", "Close SteelSeries GG first."),
    ("1038:185A", "SteelSeries Aerox 9 Wireless (wired)", "driver", "Close SteelSeries GG first."),
    ("1038:150A", "SteelSeries QCK Prism Cloth Medium", "driver", "Close SteelSeries GG first."),
    ("1038:150D", "SteelSeries QCK Prism Cloth XL", "driver", "Close SteelSeries GG first."),
    ("1038:151E", "SteelSeries QCK Prism Cloth XL Destiny Ed.", "driver", "Close SteelSeries GG first."),
    ("1038:1520", "SteelSeries QCK Prism Cloth XL Destiny 2 Lightfall Ed.", "driver", "Close SteelSeries GG first."),
    ("1038:1514", "SteelSeries QCK Prism Cloth XL CS:GO Neon Rider Ed.", "driver", "Close SteelSeries GG first."),
    ("1038:151C", "SteelSeries QCK Prism Cloth XL CS:GO Neo Noir Ed.", "driver", "Close SteelSeries GG first."),
    ("1038:1516", "SteelSeries QCK Prism Cloth 3XL", "driver", "Close SteelSeries GG first."),
    ("1038:1518", "SteelSeries QCK Prism Cloth 4XL", "driver", "Close SteelSeries GG first."),
    ("1038:151A", "SteelSeries QCK Prism Cloth 5XL", "driver", "Close SteelSeries GG first."),
    ("31E3:1100", "Wooting One", "driver", "Close Wootility first."),
    ("31E3:1101", "Wooting One", "driver", "Close Wootility first."),
    ("31E3:1102", "Wooting One", "driver", "Close Wootility first."),
    ("31E3:1103", "Wooting One", "driver", "Close Wootility first."),
    ("31E3:1200", "Wooting Two", "driver", "Close Wootility first."),
    ("31E3:1201", "Wooting Two", "driver", "Close Wootility first."),
    ("31E3:1202", "Wooting Two", "driver", "Close Wootility first."),
    ("31E3:1203", "Wooting Two", "driver", "Close Wootility first."),
    ("31E3:1210", "Wooting Two Lekker Edition", "driver", "Close Wootility first."),
    ("31E3:1211", "Wooting Two Lekker Edition", "driver", "Close Wootility first."),
    ("31E3:1212", "Wooting Two Lekker Edition", "driver", "Close Wootility first."),
    ("31E3:1213", "Wooting Two Lekker Edition", "driver", "Close Wootility first."),
    ("31E3:1220", "Wooting Two HE", "driver", "Close Wootility first."),
    ("31E3:1221", "Wooting Two HE", "driver", "Close Wootility first."),
    ("31E3:1222", "Wooting Two HE", "driver", "Close Wootility first."),
    ("31E3:1223", "Wooting Two HE", "driver", "Close Wootility first."),
    ("31E3:1230", "Wooting Two HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1231", "Wooting Two HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1232", "Wooting Two HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1233", "Wooting Two HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1300", "Wooting 60HE", "driver", "Close Wootility first."),
    ("31E3:1301", "Wooting 60HE", "driver", "Close Wootility first."),
    ("31E3:1302", "Wooting 60HE", "driver", "Close Wootility first."),
    ("31E3:1303", "Wooting 60HE", "driver", "Close Wootility first."),
    ("31E3:1310", "Wooting 60HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1311", "Wooting 60HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1312", "Wooting 60HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1313", "Wooting 60HE (ARM)", "driver", "Close Wootility first."),
    ("31E3:1320", "Wooting 60HE+", "driver", "Close Wootility first."),
    ("31E3:1321", "Wooting 60HE+", "driver", "Close Wootility first."),
    ("31E3:1322", "Wooting 60HE+", "driver", "Close Wootility first."),
    ("31E3:1323", "Wooting 60HE+", "driver", "Close Wootility first."),
    ("31E3:1340", "Wooting 60HE v2", "driver", "Close Wootility first."),
    ("31E3:1341", "Wooting 60HE v2", "driver", "Close Wootility first."),
    ("31E3:1342", "Wooting 60HE v2", "driver", "Close Wootility first."),
    ("31E3:1343", "Wooting 60HE v2", "driver", "Close Wootility first."),
    ("31E3:1400", "Wooting 80HE", "driver", "Close Wootility first."),
    ("31E3:1401", "Wooting 80HE", "driver", "Close Wootility first."),
    ("31E3:1402", "Wooting 80HE", "driver", "Close Wootility first."),
    ("31E3:1403", "Wooting 80HE", "driver", "Close Wootility first."),
    ("31E3:1510", "Wooting UwU RGB", "driver", "Close Wootility first."),
    ("31E3:1511", "Wooting UwU RGB", "driver", "Close Wootility first."),
    ("31E3:1512", "Wooting UwU RGB", "driver", "Close Wootility first."),
    ("31E3:1513", "Wooting UwU RGB", "driver", "Close Wootility first."),
    ("1B1C:1B4B", "Corsair Dark Core RGB SE (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1B7E", "Corsair Dark Core RGB Pro SE (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1B5E", "Corsair Harpoon Wireless (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1B4C", "Corsair Ironclaw Wireless (Wired)", "driver", "Close iCUE first."),
    ("1B1C:2B32", "Corsair Ironclaw Wireless SE (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1B93", "Corsair Katar Pro", "driver", "Close iCUE first."),
    ("1B1C:1BBA", "Corsair Katar Pro V2", "driver", "Close iCUE first."),
    ("1B1C:1BAC", "Corsair Katar Pro XT", "driver", "Close iCUE first."),
    ("1B1C:1BA4", "Corsair K55 RGB PRO", "driver", "Close iCUE first."),
    ("1B1C:1B6E", "Corsair K57 RGB (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1BAF", "Corsair K65 Mini", "driver", "Close iCUE first."),
    ("1B1C:1BA0", "Corsair K60 RGB PRO", "driver", "Close iCUE first."),
    ("1B1C:1B8D", "Corsair K60 RGB PRO SE", "driver", "Close iCUE first."),
    ("1B1C:1BAD", "Corsair K60 RGB PRO Low Profile", "driver", "Close iCUE first."),
    ("1B1C:1BC7", "Corsair K60 RGB PRO TKL Black", "driver", "Close iCUE first."),
    ("1B1C:1BED", "Corsair K60 RGB PRO TKL White", "driver", "Close iCUE first."),
    ("1B1C:1BFD", "Corsair K70 Core RGB", "driver", "Close iCUE first."),
    ("1B1C:1B73", "Corsair K70 RGB TKL", "driver", "Close iCUE first."),
    ("1B1C:1BB6", "Corsair K70 PRO MINI WIRELESS Black", "driver", "Close iCUE first."),
    ("1B1C:1BD3", "Corsair K70 PRO MINI WIRELESS White", "driver", "Close iCUE first."),
    ("1B1C:2B01", "Corsair K70 Core RGB TKL", "driver", "Close iCUE first."),
    ("1B1C:1BB9", "Corsair K70 RGB TKL Champion Series", "driver", "Close iCUE first."),
    ("1B1C:1BC4", "Corsair K70 RGB PRO", "driver", "Close iCUE first."),
    ("1B1C:1BB3", "Corsair K70 RGB PRO V2", "driver", "Close iCUE first."),
    ("1B1C:1BD4", "Corsair K70 PRO OPX White", "driver", "Close iCUE first."),
    ("1B1C:1B89", "Corsair K95 RGB PLATINUM XT", "driver", "Close iCUE first."),
    ("1B1C:1B7D", "Corsair K100 MX Red", "driver", "Close iCUE first."),
    ("1B1C:1B7C", "Corsair K100 RGB Optical", "driver", "Close iCUE first."),
    ("1B1C:1BC5", "Corsair K100 RGB Optical", "driver", "Close iCUE first."),
    ("1B1C:1B70", "Corsair M55 RGB PRO", "driver", "Close iCUE first."),
    ("1B1C:1B9E", "Corsair M65 RGB Ultra Wired", "driver", "Close iCUE first."),
    ("1B1C:1BB5", "Corsair M65 RGB Ultra Wireless (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1BF0", "Corsair M75 Gaming Mouse", "driver", "Close iCUE first."),
    ("1B1C:1BF1", "Corsair M75 Wireless (Wired)", "driver", "Close iCUE first."),
    ("1B1C:1BE3", "Corsair Scimitar Elite RGB", "driver", "Close iCUE first."),
    ("1B1C:1B9B", "Corsair MM700", "driver", "Close iCUE first."),
    ("1B1C:1BC9", "Corsair MM700 3XL", "driver", "Close iCUE first."),
    ("1B1C:1BA6", "Corsair Slipstream wireless receiver", "driver", "Close iCUE first. The paired keyboard or mouse is found through it."),
    ("1B1C:1B66", "Corsair Slipstream wireless receiver", "driver", "Close iCUE first. The paired keyboard or mouse is found through it."),
    ("1B1C:1B65", "Corsair Slipstream wireless receiver", "driver", "Close iCUE first. The paired keyboard or mouse is found through it."),
    ("1B1C:1BDC", "Corsair Slipstream wireless receiver", "driver", "Close iCUE first. The paired keyboard or mouse is found through it."),
    ("1B1C:2B00", "Corsair Slipstream wireless receiver", "driver", "Close iCUE first. The paired keyboard or mouse is found through it."),
    ("0951:16E5", "HyperX Alloy Origins", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0591", "HyperX Alloy Origins", "driver", "Close HyperX NGENUITY first."),
    ("0951:1734", "HyperX Alloy Origins 60", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0C8E", "HyperX Alloy Origins 60", "driver", "Close HyperX NGENUITY first."),
    ("03F0:038F", "HyperX Alloy Origins 65", "driver", "Close HyperX NGENUITY first."),
    ("0951:1711", "HyperX Alloy Elite 2", "driver", "Close HyperX NGENUITY first."),
    ("03F0:058F", "HyperX Alloy Elite 2", "driver", "Close HyperX NGENUITY first."),
    ("0951:16E6", "HyperX Alloy Origins Core", "driver", "Close HyperX NGENUITY first."),
    ("03F0:098F", "HyperX Alloy Origins Core", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0CC2", "HyperX Origins 2 65", "driver", "Close HyperX NGENUITY first."),
    ("03F0:08C2", "HyperX Eve 1800", "driver", "Close HyperX NGENUITY first."),
    ("0951:16D3", "HyperX Pulsefire Surge", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0490", "HyperX Pulsefire Surge", "driver", "Close HyperX NGENUITY first."),
    ("0951:16D7", "HyperX Pulsefire FPS Pro", "driver", "Close HyperX NGENUITY first."),
    ("0951:16DE", "HyperX Pulsefire Core", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0D8F", "HyperX Pulsefire Core", "driver", "Close HyperX NGENUITY first."),
    ("0951:16E1", "HyperX Pulsefire Dart (wireless)", "driver", "Close HyperX NGENUITY first."),
    ("03F0:068E", "HyperX Pulsefire Dart (wireless)", "driver", "Close HyperX NGENUITY first."),
    ("0951:16E2", "HyperX Pulsefire Dart", "driver", "Close HyperX NGENUITY first."),
    ("03F0:088E", "HyperX Pulsefire Dart", "driver", "Close HyperX NGENUITY first."),
    ("0951:16E4", "HyperX Pulsefire Raid", "driver", "Close HyperX NGENUITY first."),
    ("0951:1727", "HyperX Pulsefire Haste", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0F8F", "HyperX Pulsefire Haste", "driver", "Close HyperX NGENUITY first."),
    ("0951:1705", "HyperX Fury Ultra", "driver", "Close HyperX NGENUITY first."),
    ("03F0:0F8D", "HyperX Pulsefire Mat", "driver", "Close HyperX NGENUITY first."),
    ("0951:1741", "HyperX Pulsefire Mat RGB XL", "driver", "Close HyperX NGENUITY first."),
    ("046D:C336", "Logitech G213", "driver", "Close G HUB first."),
    ("046D:C33F", "Logitech G815", "driver", "Close G HUB first."),
    ("046D:C232", "Logitech G813", "driver", "Close G HUB first."),
    ("046D:C24A", "Logitech G600", "driver", "Close G HUB first."),
    ("1E7D:2DE6", "Roccat Burst Core", "driver", "Close Roccat Swarm first."),
    ("1E7D:2DE1", "Roccat Burst Pro", "driver", "Close Roccat Swarm first."),
    ("1E7D:2C88", "Roccat Kone Pro", "driver", "Close Roccat Swarm first."),
    ("1E7D:2E27", "Roccat Kone AIMO", "driver", "Close Roccat Swarm first."),
    ("1E7D:2E2C", "Roccat Kone AIMO 16K", "driver", "Close Roccat Swarm first."),
    ("1E7D:2E22", "Roccat Kone XTD", "driver", "Close Roccat Swarm first."),
    ("1E7D:2CA6", "Roccat Burst Pro Air", "driver", "Close Roccat Swarm first."),
    ("1E7D:2C8E", "Roccat Kone Pro Air", "driver", "Close Roccat Swarm first."),
    ("1E7D:2C92", "Roccat Kone Pro Air", "driver", "Close Roccat Swarm first."),
    ("1E7D:303E", "Roccat Horde AIMO", "driver", "Close Roccat Swarm first."),
    ("1E7D:3A34", "Roccat Elo 7.1", "driver", "Close Roccat Swarm first."),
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
    ("2516:1011", "Cooler Master ARGB controller", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0173", "Cooler Master ARGB Gen 2 A1", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01C9", "Cooler Master ARGB Gen 2 A1 V2", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01CB", "Cooler Master ARGB Gen 2 A1 Mini", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:004F", "Cooler Master RGB LED controller", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:003C", "Cooler Master MasterKeys Pro S", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:003B", "Cooler Master MasterKeys Pro L", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0047", "Cooler Master MasterKeys Pro L White", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:014B", "Cooler Master SK622 White", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0149", "Cooler Master SK622 Black", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0089", "Cooler Master SK630", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:008D", "Cooler Master SK650", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:015D", "Cooler Master SK652", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01AB", "Cooler Master SK653", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:009F", "Cooler Master CK530", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0147", "Cooler Master CK530 V2", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0145", "Cooler Master CK550 V2", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:007F", "Cooler Master CK550 V1 / CK552", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:008F", "Cooler Master MK730", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0067", "Cooler Master MK750", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:014F", "Cooler Master CK351", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:016D", "Cooler Master CK721", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0183", "Cooler Master CK721 (2.4 GHz dongle)", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01EE", "Cooler Master CK721 LINE", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01F2", "Cooler Master CK721 LINE (2.4 GHz dongle)", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:016F", "Cooler Master MK721", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01C3", "Cooler Master MK721 (2.4 GHz dongle)", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0065", "Cooler Master MM530", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0101", "Cooler Master MM711", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0169", "Cooler Master MM712", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0141", "Cooler Master MM720", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0165", "Cooler Master MM730", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0109", "Cooler Master MP750 XL", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0107", "Cooler Master MP750 Large", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0105", "Cooler Master MP750 Medium", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:014D", "Cooler Master Radeon RX 6000 GPU lighting", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:015B", "Cooler Master Radeon RX 6900 GPU lighting", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01BB", "Cooler Master GM27-FQS ARGB monitor", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01BF", "Cooler Master GM34-CWQ ARGB monitor", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:01A9", "Cooler Master GD160 ARGB gaming desk", "driver", "Close MasterPlus+ first: only one program can drive it."),
    ("2516:0069", "Cooler Master MK850", "unsupported", "OpenRGB lists this keyboard but has no working driver for it yet."),
    ("2516:0157", "Cooler Master SK620 Black", "unsupported", "OpenRGB lists this keyboard but has no working driver for it yet."),
    ("2516:0159", "Cooler Master SK620 White", "unsupported", "OpenRGB lists this keyboard but has no working driver for it yet."),
    ("20D6:4002", "PowerA Spectra Enhanced Wired Controller", "unsupported", "LED modes are switched with the button on the back of the controller; no software interface."),
    ("046D:085C", "Logitech C922 Pro Stream Webcam", "none", ""),
    ("07CA:3510", "AVerMedia AM310 USB Microphone", "none", ""),
    ("046D:C214", "Logitech Attack 3 joystick", "none", ""),
    ("045E:02FF", "Xbox controller adapter", "none", ""),
    ("1058:25A2", "WD Elements USB drive", "none", ""),
];
const IGNORE_VID: &[&str] = &["05E3", "0A05", "174C", "8087", "1D6B", "0BDA", "2109"];

const CONFLICT_APPS: &[(&str, &str)] = &[
    ("ArmouryCrate.Service", "Armoury Crate"), ("LightingService", "ASUS Aura (LightingService)"), ("lghub_agent", "Logitech G HUB"), ("lghub", "Logitech G HUB"), ("LCore", "Logitech Gaming Software"),
    ("SteelSeriesGG", "SteelSeries GG"), ("iCUE", "Corsair iCUE"), ("SignalRgb", "SignalRGB"), ("MysticLight", "MSI Mystic Light"), ("MSI.CentralServer", "MSI Center"),
    ("L-Connect 3", "Lian Li L-Connect 3"), ("L-Connect", "Lian Li L-Connect"), ("MasterPlus", "Cooler Master MasterPlus+"), ("MasterCTRL", "Cooler Master MasterCTRL"), ("Polychrome RGB", "ASRock Polychrome RGB"), ("RzSynapse", "Razer Synapse"), ("Razer Synapse", "Razer Synapse"), ("RazerAppEngine", "Razer Synapse 4"), ("Wootility", "Wootility"), ("ROCCAT_Swarm", "Roccat Swarm"), ("NGenuity2", "HyperX NGENUITY"), ("Creative.App", "Creative App"), ("TTRGBPlus", "Thermaltake TT RGB Plus"), ("OpenRGB", "OpenRGB"), ("NZXT CAM", "NZXT CAM"), ("RGBFusion", "Gigabyte RGB Fusion"), ("GCC", "GIGABYTE Control Center"), ("PrecisionX_x64", "EVGA Precision X1"), ("ThunderMaster", "Palit ThunderMaster"), ("ExperTool", "Gainward EXPERTool"), ("iGameCenter", "Colorful iGame Center"), ("VelocityX", "PNY VelocityX"), ("HWiNFO64", "HWiNFO (can disturb Corsair controllers while it polls them)"), ("FanControl", "Fan Control (can disturb Corsair controllers while it polls them)"),
];

fn run_ps() -> Result<Value, String> {
    let out = hidden_command("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", PS]).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(text.trim()).map_err(|_| "Could not read hardware info".to_string())
}

fn arr(v: &Value) -> Vec<Value> { match v { Value::Null => vec![], Value::Array(a) => a.clone(), x => vec![x.clone()] } }
fn s(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), x => x.to_string() } }
fn gb(v: &Value) -> i64 { (v.as_f64().unwrap_or(0.0) / 1073741824.0).round() as i64 }

/// Some(true): the part number names an RGB kit. None: it can't tell. G.Skill DDR4 / DDR5 modules store only the
/// base part number (F5-7200J3445G16G), without the -TZ5RK / -RS5K ending that says which kit it is, so the
/// same number can be a Trident Z5 RGB or a plain Ripjaws. Some(false): no sign of RGB.
fn ram_rgb(part: &str) -> Option<bool> {
    let p = part.trim().to_uppercase();
    if ["-RS", "-RIS", "RIPJAWS", "-RV", "-AO", "-FX"].iter().any(|k| p.contains(k)) { return Some(false); }
    if ram_has_rgb(&p) { return Some(true); }
    if p.starts_with("F4-") || p.starts_with("F5-") { return None; }
    Some(false)
}

fn ram_has_rgb(part: &str) -> bool {
    let p = part.to_uppercase();
    if ["TZR", "TRZ", "TZ5R", "TZ5N", "TRIDENT", "ROYAL", "NEO"].iter().any(|k| p.contains(k)) { return true; }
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
        let rgb = ram_rgb(&s(&m["PartNumber"]));
        let ctl = find(&|c| c["type"] == "DRAM");
        items.push(json!({ "category": "Memory", "name": format!("{} {}", s(&m["Manufacturer"]), s(&m["PartNumber"]).trim()), "detail": format!("{} GB · {} · {} MT/s", gb(&m["Capacity"]), s(&m["DeviceLocator"]), s(&m["ConfiguredClockSpeed"])),
            "rgb": if ctl.is_some() { "controlled" } else if rgb == Some(false) { "none" } else { "unknown" },
            "note": if ctl.is_some() { "Built-in driver" }
                else if rgb == Some(true) { "This part number suggests RGB, but the app can't control memory lighting yet." }
                else if rgb.is_none() { "The module only reports its base part number, so the app can't tell whether this kit has RGB (it could be a Trident Z5 RGB or a plain Ripjaws). The app can't control memory lighting yet." }
                else { "The part number shows no sign of RGB. If the sticks do light up, the app can't control memory lighting yet." } }));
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
