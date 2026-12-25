//! Persistent settings + lighting profiles: config.json in %APPDATA%\SiR RGB Commander
//! (the same file and format as the 1.x Electron build, so profiles carry over).

use crate::effects;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn default_settings() -> Value {
    json!({
        "fps": 30, "power": true, "launchAtLogin": false, "startMinimized": false, "closeToTray": true, "minimizeToTray": false, "offWhenAway": false, "autoReconnect": true, "appProfiles": [], "gamingFps": 0, "scheduleOn": false, "scheduleFrom": "23:00", "scheduleTo": "07:00", "scheduleAction": "dim", "scheduleBrightness": 20, "scheduleProfile": "", "scheduleDays": [0, 1, 2, 3, 4, 5, 6], "maxRate": {},
        "hotkeys": true, "keybinds": {}, "audioDevice": "default-output", "audioGain": 100, "onExit": "keep",
        "colorOrder": {}, "zoneSizes": {}, "accent": "#7c5cff", "checkUpdates": true, "networkLights": false, "networkHosts": "", "networkPaired": []
    })
}

pub fn default_keybinds() -> Value {
    json!({
        "power": "CommandOrControl+Alt+L", "brightUp": "CommandOrControl+Alt+Up", "brightDown": "CommandOrControl+Alt+Down",
        "nextProfile": "CommandOrControl+Alt+Right", "prevProfile": "CommandOrControl+Alt+Left", "profileDigits": "CommandOrControl+Alt"
    })
}

fn effect(id: &str, over: Value) -> Value {
    let mut p = effects::defaults(id);
    if let (Some(o), Some(m)) = (p.as_object_mut(), over.as_object()) { for (k, v) in m { o.insert(k.clone(), v.clone()); } }
    json!({ "effect": id, "params": p })
}
fn make_profile(global: Value, brightness: i64) -> Value { json!({ "brightness": brightness, "span": true, "global": global, "devices": {}, "zones": {} }) }

fn default_profiles() -> Value {
    let mut m = Map::new();
    m.insert("Rainbow".into(), make_profile(effect("rainbowWave", json!({})), 100));
    m.insert("Cyber".into(), make_profile(effect("colorWave", json!({ "colors": ["#ff0080", "#7a00ff", "#00e0ff"], "speed": 35 })), 100));
    m.insert("Aurora Night".into(), make_profile(effect("aurora", json!({})), 70));
    m.insert("Music".into(), make_profile(effect("audioSpectrum", json!({})), 100));
    m.insert("Static White".into(), make_profile(effect("static", json!({ "color": "#ffffff" })), 60));
    Value::Object(m)
}

pub struct Store {
    pub dir: PathBuf,
    file: PathBuf,
    pub data: Value, // { settings, activeProfile, profiles }
    dirty_at: Option<Instant>,
}

impl Store {
    pub fn open() -> Store {
        let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("SiR RGB Commander");
        let file = dir.join("config.json");
        let mut data = json!({ "settings": default_settings(), "activeProfile": "Rainbow", "profiles": default_profiles() });
        if let Ok(text) = std::fs::read_to_string(&file) {
            if let Ok(d) = serde_json::from_str::<Value>(&text) {
                if let Some(s) = d.get("settings").and_then(|s| s.as_object()) {
                    let ds = data["settings"].as_object_mut().unwrap();
                    for (k, v) in s { ds.insert(k.clone(), v.clone()); }
                }
                if let Some(p) = d.get("profiles").filter(|p| p.as_object().map(|o| !o.is_empty()).unwrap_or(false)) { data["profiles"] = p.clone(); }
                let active = d.get("activeProfile").and_then(|a| a.as_str()).filter(|a| data["profiles"].get(*a).is_some()).map(String::from);
                data["activeProfile"] = json!(active.unwrap_or_else(|| data["profiles"].as_object().unwrap().keys().next().cloned().unwrap_or_default()));
            }
        }
        migrate(&mut data);
        Store { dir, file, data, dirty_at: None }
    }

    pub fn settings(&self) -> &Value { &self.data["settings"] }
    pub fn settings_mut(&mut self) -> &mut Map<String, Value> { self.data["settings"].as_object_mut().unwrap() }
    pub fn setting_bool(&self, k: &str) -> bool { self.settings().get(k).and_then(|v| v.as_bool()).unwrap_or(false) }
    pub fn active(&self) -> String { self.data["activeProfile"].as_str().unwrap_or("").to_string() }
    pub fn profile(&self) -> &Value { &self.data["profiles"][self.active()] }
    pub fn profile_mut(&mut self) -> &mut Value { let a = self.active(); &mut self.data["profiles"][a] }
    pub fn profiles(&self) -> &Map<String, Value> { self.data["profiles"].as_object().unwrap() }
    pub fn profile_names(&self) -> Vec<String> { self.profiles().keys().cloned().collect() }

    pub fn keybinds(&self) -> Value {
        let mut k = default_keybinds();
        if let Some(m) = self.settings().get("keybinds").and_then(|v| v.as_object()) { for (a, b) in m { k[a] = b.clone(); } }
        k
    }

    /// Marks the config as changed; it is written shortly after (see flush).
    pub fn save(&mut self) { self.dirty_at = Some(Instant::now()); }
    pub fn flush(&mut self, force: bool) {
        if let Some(t) = self.dirty_at {
            if force || t.elapsed() >= Duration::from_millis(400) {
                self.dirty_at = None;
                let _ = std::fs::create_dir_all(&self.dir);
                let tmp = self.file.with_extension("json.tmp");
                if let Ok(text) = serde_json::to_string_pretty(&self.data) {
                    if std::fs::write(&tmp, text).is_ok() { let _ = std::fs::rename(&tmp, &self.file); }
                }
            }
        }
    }

    pub fn set_settings(&mut self, patch: &Value) {
        if let Some(p) = patch.as_object() { let s = self.settings_mut(); for (k, v) in p { s.insert(k.clone(), v.clone()); } }
        self.save();
    }
    pub fn set_active(&mut self, name: &str) -> bool {
        if self.profiles().contains_key(name) { self.data["activeProfile"] = json!(name); self.save(); true } else { false }
    }

    pub fn unique_name(&self, base: &str) -> String {
        let base = if base.trim().is_empty() { "Profile".to_string() } else { base.trim().to_string() };
        let mut n = base.clone(); let mut i = 2;
        while self.profiles().contains_key(&n) { n = format!("{base} {i}"); i += 1; }
        n
    }
    pub fn create_profile(&mut self, name: &str, copy_from: Option<&str>) -> String {
        let name = self.unique_name(name);
        let p = copy_from.and_then(|c| self.profiles().get(c).cloned()).unwrap_or_else(|| make_profile(effect("rainbowWave", json!({})), 100));
        self.data["profiles"].as_object_mut().unwrap().insert(name.clone(), p);
        self.save();
        name
    }
    pub fn rename_profile(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || !self.profiles().contains_key(from) || self.profiles().contains_key(to) { return false; }
        let mut out = Map::new();
        for (k, v) in self.profiles() { out.insert(if k == from { to.to_string() } else { k.clone() }, v.clone()); }
        self.data["profiles"] = Value::Object(out);
        if self.active() == from { self.data["activeProfile"] = json!(to); }
        self.save();
        true
    }
    pub fn delete_profile(&mut self, name: &str) -> bool {
        if self.profiles().len() <= 1 { return false; }
        self.data["profiles"].as_object_mut().unwrap().shift_remove(name);
        if self.active() == name { let first = self.profile_names()[0].clone(); self.data["activeProfile"] = json!(first); }
        self.save();
        true
    }
    pub fn move_profile(&mut self, name: &str, dir: i64) -> bool {
        let mut names = self.profile_names();
        let Some(i) = names.iter().position(|n| n == name) else { return false };
        let j = i as i64 + dir;
        if j < 0 || j >= names.len() as i64 { return false; }
        names.swap(i, j as usize);
        let mut out = Map::new();
        for n in names { out.insert(n.clone(), self.profiles()[&n].clone()); }
        self.data["profiles"] = Value::Object(out);
        self.save();
        true
    }
    pub fn import_profile(&mut self, name: &str, data: &Value) -> Result<String, String> {
        if !data.is_object() || data.get("global").is_none() { return Err("Not a SiR RGB Commander profile".into()); }
        let name = self.unique_name(name);
        let mut p = make_profile(effect("rainbowWave", json!({})), 100);
        for (k, v) in data.as_object().unwrap() { p[k] = v.clone(); }
        self.data["profiles"].as_object_mut().unwrap().insert(name.clone(), p);
        self.save();
        Ok(name)
    }
}

/// CPU Load used to take a list of colours spread evenly over 0-100 %. Keep custom colours as the low / medium / high stops.
fn migrate(data: &mut Value) {
    let fix = |e: &mut Value| {
        if e.get("effect").and_then(|v| v.as_str()) != Some("cpuLoad") { return; }
        let Some(pm) = e.get_mut("params").and_then(|v| v.as_object_mut()) else { return };
        if pm.contains_key("low") { return; }
        let Some(cols) = pm.remove("colors").and_then(|v| v.as_array().cloned()).filter(|c| !c.is_empty()) else { return };
        let n = cols.len();
        pm.insert("low".into(), cols[0].clone());
        pm.insert("mid".into(), cols[n / 2].clone());
        pm.insert("high".into(), cols[n - 1].clone());
        pm.insert("lowAt".into(), json!(0)); pm.insert("midAt".into(), json!(50)); pm.insert("highAt".into(), json!(100));
    };
    if let Some(profs) = data.get_mut("profiles").and_then(|v| v.as_object_mut()) {
        for pr in profs.values_mut() {
            if let Some(g) = pr.get_mut("global") { fix(g); }
            if let Some(z) = pr.get_mut("zones").and_then(|v| v.as_object_mut()) { for v in z.values_mut() { fix(v); } }
        }
    }
}
