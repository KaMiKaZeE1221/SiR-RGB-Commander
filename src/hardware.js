// System hardware inventory + RGB capability assessment for the "Hardware" page.
'use strict';
const { execFile } = require('child_process');

const PS = `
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
Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match '^USB\\\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}\\\\' } | ForEach-Object {
  $d = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_BusReportedDeviceDesc).Data
  $usb += [pscustomobject]@{ id=$_.InstanceId; name=$_.FriendlyName; desc=$d; cls=$_.Class }
}
$o.usb=$usb
$o.procs=@(Get-Process | Select-Object -ExpandProperty Name -Unique)
$o | ConvertTo-Json -Depth 4 -Compress
`;

// Known USB devices: VID:PID -> description and RGB support status.
const USB_DB = {
  '0B05:1939': { name: 'ASUS Aura LED controller (motherboard)', rgb: 'driver' },
  '046D:C08B': { name: 'Logitech G502 HERO', rgb: 'driver' },
  '03F0:0B8F': { name: 'HyperX Alloy MKW100 keyboard', rgb: 'driver' },
  '264A:2329': { name: 'Thermaltake Toughpower iRGB PLUS (PSU USB link)', rgb: 'driver' },
  '0B05:19AF': { name: 'ASUS Aura LED controller (motherboard)', rgb: 'driver' },
  '0B05:1AA6': { name: 'ASUS Aura LED controller (motherboard)', rgb: 'driver' },
  '0B05:1BED': { name: 'ASUS Aura LED controller (motherboard)', rgb: 'driver' },
  '0B05:18F3': { name: 'ASUS Aura LED controller (motherboard)', rgb: 'driver' },
  '0B05:1AAE': { name: 'ASUS ROG Strix Scope II 96 Wireless (USB cable)', rgb: 'driver' },
  '0B05:1ACE': { name: 'ASUS ROG Omni receiver', rgb: 'unsupported', note: 'Lighting over the 2.4 GHz receiver is not supported yet; connect the keyboard with its USB cable.' },
  '046D:C095': { name: 'Logitech G502 X PLUS', rgb: 'driver' },
  '046D:C547': { name: 'Logitech LIGHTSPEED receiver', rgb: 'driver' },
  '046D:C539': { name: 'Logitech LIGHTSPEED receiver', rgb: 'driver' },
  '1B1C:0C2A': { name: 'Corsair Commander Core XT', rgb: 'driver', note: 'Close iCUE first: only one program can drive it.' },
  '1B1C:0C1C': { name: 'Corsair Commander Core', rgb: 'driver', note: 'Close iCUE first: only one program can drive it.' },
  '20D6:4002': { name: 'PowerA Spectra Enhanced Wired Controller', rgb: 'unsupported', note: 'LED modes are switched with the button on the back of the controller; no software interface.' },
  '046D:085C': { name: 'Logitech C922 Pro Stream Webcam', rgb: 'none' },
  '07CA:3510': { name: 'AVerMedia AM310 USB Microphone', rgb: 'none' },
  '046D:C214': { name: 'Logitech Attack 3 joystick', rgb: 'none' },
  '045E:02FF': { name: 'Xbox controller adapter', rgb: 'none' },
  '1058:25A2': { name: 'WD Elements USB drive', rgb: 'none' },
};
const IGNORE_VID = ['05E3', '0A05', '174C', '8087', '1D6B', '0BDA', '2109'];

const CONFLICT_APPS = {
  'ArmouryCrate.Service': 'Armoury Crate', 'LightingService': 'ASUS Aura (LightingService)', 'lghub_agent': 'Logitech G HUB', 'lghub': 'Logitech G HUB',
  'SteelSeriesGG': 'SteelSeries GG', 'iCUE': 'Corsair iCUE', 'SignalRgb': 'SignalRGB', 'MysticLight': 'MSI Mystic Light', 'MSI.CentralServer': 'MSI Center',
  'RzSynapse': 'Razer Synapse', 'NGenuity2': 'HyperX NGENUITY', 'Creative.App': 'Creative App', 'TTRGBPlus': 'Thermaltake TT RGB Plus', 'OpenRGB': 'OpenRGB',
};

function run() {
  return new Promise((resolve, reject) => {
    execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', PS], { windowsHide: true, maxBuffer: 16 * 1024 * 1024, timeout: 60000 }, (err, out) => {
      if (err && !out) return reject(err);
      try { resolve(JSON.parse(out.trim())); } catch (e) { reject(new Error('Could not read hardware info')); }
    });
  });
}

const arr = v => (v == null ? [] : Array.isArray(v) ? v : [v]);
const gb = b => Math.round(Number(b) / 1073741824);

function ramHasRgb(part) {
  part = String(part || '').toUpperCase();
  if (/^F4-.*-(\d+)G?(TZR|TZRX|TZRS|TZKW?|TRS|TZN|TRG|TRCK|TZRK|GTZR|TRS)/.test(part)) return true; // G.Skill Trident Z RGB / Royal / Neo / Ripjaws S5? (approx)
  if (/TZR|TRZ|TRIDENT|ROYAL|NEO/.test(part)) return true;
  if (/^CMW|^CMH|^CMG|^CMT|^CMN/.test(part)) return true; // Corsair Vengeance RGB / Dominator
  if (/^KF.*A$|^KF.*AK/.test(part)) return true; // Kingston Fury Beast RGB
  return false;
}

async function scan(controllers) {
  const raw = await run();
  const items = [];
  const has = (re) => controllers.find(c => re.test(c.name) || re.test(c.description || ''));

  const board = raw.board || {};
  const mbCtl = has(/B550|ASUS|motherboard/i) && controllers.find(c => c.type === 'Motherboard');
  items.push({ category: 'Motherboard', name: `${board.Manufacturer || ''} ${board.Product || ''}`.trim(), detail: `BIOS ${raw.bios?.SMBIOSBIOSVersion || '?'}`,
    rgb: mbCtl ? 'controlled' : 'unknown', note: mbCtl ? `Built-in driver: ${mbCtl.zones.map(z => `${z.name} (${z.count} LEDs)`).join(', ')}` : 'No supported controller found' });

  if (raw.cpu) items.push({ category: 'CPU', name: String(raw.cpu.Name).trim(), detail: `${raw.cpu.NumberOfCores} cores / ${raw.cpu.NumberOfLogicalProcessors} threads`, rgb: 'none', note: 'CPU cooler lighting (if any) is wired to a motherboard RGB header.' });

  for (const g of arr(raw.gpu)) {
    const ctl = controllers.find(c => c.type === 'GPU');
    items.push({ category: 'Graphics', name: g.Name, detail: `Driver ${g.DriverVersion}`, rgb: ctl ? 'controlled' : 'unknown', note: ctl ? `Built-in driver: "${ctl.name}" (${ctl.ledCount} LEDs, ${ctl.modes.length} modes)` : 'No RGB controller detected for this card' });
  }

  for (const m of arr(raw.ram)) {
    const rgb = ramHasRgb(m.PartNumber);
    const ctl = controllers.find(c => c.type === 'DRAM');
    items.push({ category: 'Memory', name: `${m.Manufacturer} ${String(m.PartNumber).trim()}`, detail: `${gb(m.Capacity)} GB · ${m.DeviceLocator} · ${m.ConfiguredClockSpeed} MT/s`,
      rgb: ctl ? 'controlled' : rgb ? 'unknown' : 'none',
      note: ctl ? 'Built-in driver' : rgb ? 'This part number suggests RGB, but there is no built-in driver for it yet.' : 'This kit has no LEDs (e.g. G.Skill Ripjaws V uses a plain heatspreader).' });
  }

  for (const s of arr(raw.sound)) {
    if (/AE-5|Sound ?Blaster/i.test(s.Name)) {
      const ctl = controllers.find(c => /AE-5|SoundBlaster/i.test(c.name));
      items.push({ category: 'Sound card', name: s.Name, detail: 'PCIe', rgb: ctl ? 'controlled' : 'unknown', note: ctl ? `Built-in driver: ${ctl.zones.map(z => `${z.name} (${z.count} LEDs)`).join(', ')}` : 'No supported controller found' });
    } else if (!/Virtual|Sonar|Streaming|USB Audio/i.test(s.Name)) {
      items.push({ category: 'Audio', name: s.Name, detail: '', rgb: 'none', note: '' });
    }
  }

  for (const d of arr(raw.disk)) items.push({ category: 'Storage', name: d.Model, detail: `${gb(d.Size)} GB · ${d.InterfaceType}`, rgb: 'none', note: '' });

  const seen = new Set();
  for (const u of arr(raw.usb)) {
    const m = /VID_([0-9A-F]{4})&PID_([0-9A-F]{4})/i.exec(u.id); if (!m) continue;
    const vp = `${m[1]}:${m[2]}`.toUpperCase();
    if (seen.has(vp) || IGNORE_VID.includes(m[1].toUpperCase())) continue;
    seen.add(vp);
    const known = USB_DB[vp];
    const ctl = controllers.find(c => (c.location || '').toUpperCase().includes(`VID_${m[1]}&PID_${m[2]}`.toUpperCase()));
    let rgb = ctl ? 'controlled' : known ? (known.rgb === 'driver' ? 'unknown' : known.rgb) : 'unknown';
    let note = ctl ? `Built-in driver: "${ctl.name}"` : known?.note || (known?.rgb === 'none' ? '' : 'No built-in driver for this device');
    const name = known?.name || u.desc || u.name;
    const category = /264A:2329/.test(vp) ? 'Power supply' : 'USB device';
    items.push({ category, name, detail: `USB ${vp}`, rgb, note });
  }

  const conflicts = arr(raw.procs).filter(p => CONFLICT_APPS[p]).map(p => CONFLICT_APPS[p]).filter((v, i, a) => a.indexOf(v) === i);
  return { os: raw.os, items, conflicts };
}

async function conflictsOnly() {
  return new Promise(resolve => {
    execFile('tasklist.exe', ['/fo', 'csv', '/nh'], { windowsHide: true, maxBuffer: 8 * 1024 * 1024 }, (e, out) => {
      if (e) return resolve([]);
      const names = new Set(out.split(/\r?\n/).map(l => (l.split('","')[0] || '').replace(/^"/, '').replace(/\.exe$/i, '')));
      resolve([...new Set(Object.keys(CONFLICT_APPS).filter(k => names.has(k)).map(k => CONFLICT_APPS[k]))]);
    });
  });
}

module.exports = { scan, conflictsOnly };
