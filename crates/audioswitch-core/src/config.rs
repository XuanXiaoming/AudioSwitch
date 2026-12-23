use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

pub const APP_DIR: &str = "AudioSwitch";
pub const REG_VALUE: &str = "AudioSwitch";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LanguagePref {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "ko")]
    Ko,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RuleMode {
    #[default]
    Auto,
    Prefer,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Flow {
    Output,
    Input,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRule {
    pub mode: RuleMode,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub output_next: String,
    pub output_prev: String,
    pub input_next: String,
    pub input_prev: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            output_next: "Ctrl+Alt+Down".into(),
            output_prev: "Ctrl+Alt+Up".into(),
            input_next: "Ctrl+Alt+Right".into(),
            input_prev: "Ctrl+Alt+Left".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub language: LanguagePref,
    pub autostart: bool,
    pub start_minimized: bool,
    pub theme: ThemePref,
    pub always_on_top: bool,
    pub auto_switch: bool,
    pub osd: bool,
    pub show_hfp: bool,
    pub debounce_ms: u64,
    pub hotkeys: HotkeyConfig,
    pub output_order: Vec<String>,
    pub input_order: Vec<String>,
    pub device_rules: BTreeMap<String, DeviceRule>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            language: LanguagePref::System,
            autostart: false,
            start_minimized: true,
            theme: ThemePref::System,
            always_on_top: false,
            auto_switch: true,
            osd: true,
            show_hfp: false,
            debounce_ms: 600,
            hotkeys: HotkeyConfig::default(),
            output_order: Vec::new(),
            input_order: Vec::new(),
            device_rules: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn order(&self, flow: Flow) -> &Vec<String> {
        match flow {
            Flow::Output => &self.output_order,
            Flow::Input => &self.input_order,
        }
    }

    pub fn order_mut(&mut self, flow: Flow) -> &mut Vec<String> {
        match flow {
            Flow::Output => &mut self.output_order,
            Flow::Input => &mut self.input_order,
        }
    }

    pub fn rule_mode(&self, key: &str) -> RuleMode {
        self.device_rules
            .get(key)
            .map(|r| r.mode)
            .unwrap_or(RuleMode::Auto)
    }

    pub fn set_rule(&mut self, key: &str, mode: RuleMode, name: &str, flow: Flow) {
        if mode == RuleMode::Auto {
            self.device_rules.remove(key);
        } else {
            self.device_rules.insert(
                key.to_string(),
                DeviceRule {
                    mode,
                    name: name.to_string(),
                },
            );
        }
        // keep the order list containing this device for the flow
        let order = self.order_mut(flow);
        if !order.iter().any(|k| k == key) {
            order.push(key.to_string());
        }
    }

    /// Move a device one step up or down in the cycling order for a flow.
    pub fn move_in_order(&mut self, flow: Flow, key: &str, delta: i32) {
        let order = self.order_mut(flow);
        let Some(pos) = order.iter().position(|k| k == key) else {
            return;
        };
        let target = pos as i32 + delta;
        if target < 0 || target as usize >= order.len() {
            return;
        }
        order.swap(pos, target as usize);
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join(APP_DIR)
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load() -> Config {
    let path = config_path();
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Config>(&text) {
            Ok(cfg) => cfg,
            Err(_) => {
                // Keep the broken file for inspection instead of losing it silently.
                let _ = fs::rename(&path, path.with_extension("json.bak"));
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

pub fn save(cfg: &Config) -> io::Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let path = dir.join("config.json");
    let tmp = dir.join("config.json.tmp");
    let text = serde_json::to_string_pretty(cfg).map_err(io::Error::other)?;
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_sane() {
        let cfg = Config::default();
        assert_eq!(cfg.debounce_ms, 600);
        assert!(cfg.auto_switch);
        assert!(!cfg.autostart);
        assert!(!cfg.show_hfp);
        assert_eq!(cfg.hotkeys.output_next, "Ctrl+Alt+Down");
    }

    #[test]
    fn rule_roundtrip_and_order_ops() {
        let mut cfg = Config::default();
        cfg.set_rule("a", RuleMode::Prefer, "A", Flow::Output);
        cfg.set_rule("b", RuleMode::Ignore, "B", Flow::Output);
        cfg.set_rule("c", RuleMode::Auto, "C", Flow::Output);
        assert_eq!(cfg.order(Flow::Output), &vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        assert_eq!(cfg.rule_mode("a"), RuleMode::Prefer);
        assert_eq!(cfg.rule_mode("b"), RuleMode::Ignore);
        assert_eq!(cfg.rule_mode("c"), RuleMode::Auto);
        cfg.move_in_order(Flow::Output, "b", -1);
        assert_eq!(cfg.order(Flow::Output), &vec!["b".to_string(), "a".to_string(), "c".to_string()]);
        cfg.move_in_order(Flow::Output, "b", -1); // out of range, no-op
        cfg.move_in_order(Flow::Output, "c", 1); // out of range, no-op
        assert_eq!(cfg.order(Flow::Output), &vec!["b".to_string(), "a".to_string(), "c".to_string()]);
        cfg.set_rule("a", RuleMode::Auto, "A", Flow::Output);
        assert_eq!(cfg.rule_mode("a"), RuleMode::Auto);
    }

    #[test]
    fn deserializes_partial_json() {
        let cfg: Config = serde_json::from_str(r#"{"language":"ja","autostart":true}"#).unwrap();
        assert_eq!(cfg.language, LanguagePref::Ja);
        assert!(cfg.autostart);
        assert_eq!(cfg.hotkeys.input_prev, "Ctrl+Alt+Left");
    }
}
