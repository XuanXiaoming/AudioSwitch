use crate::config::{Config, Flow, RuleMode};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub key: String,
    /// OS endpoint id (IMMDevice::GetId), used to call SetDefaultEndpoint.
    pub id: String,
    pub name: String,
    pub flow: Flow,
    pub enumerator: String,
    pub active: bool,
    pub is_default: bool,
}

impl Device {
    pub fn is_hfp(&self) -> bool {
        self.enumerator.eq_ignore_ascii_case("BTHHFENUM")
    }
    pub fn is_bluetooth(&self) -> bool {
        let e = self.enumerator.to_ascii_uppercase();
        e == "BTHENUM" || e == "BTHHFENUM"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Switch the default endpoint of `flow` to `key` / `id`.
    Switch { flow: Flow, id: String, key: String, auto: bool },
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub devices: Vec<Device>,
    /// Actual OS default endpoint id per flow (eMultimedia role).
    pub defaults: HashMap<Flow, Option<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct SwitchEngine {
    active: HashMap<Flow, Vec<Device>>,
    default_id: HashMap<Flow, Option<String>>,
    stacks: HashMap<Flow, Vec<String>>,
}

impl SwitchEngine {
    /// Establish the baseline from the current system state without switching anything.
    pub fn new(snapshot: Snapshot) -> Self {
        let mut engine = Self::default();
        for flow in [Flow::Output, Flow::Input] {
            let active: Vec<Device> = snapshot
                .devices
                .iter()
                .filter(|d| d.flow == flow && d.active)
                .cloned()
                .collect();
            let default_id = snapshot.defaults.get(&flow).cloned().flatten();
            if let Some(dev) = active.iter().find(|d| Some(d.id.as_str()) == default_id.as_deref()) {
                engine.push_stack(flow, &dev.key);
            }
            engine.active.insert(flow, active);
            engine.default_id.insert(flow, default_id);
        }
        engine
    }

    pub fn active_devices(&self, flow: Flow) -> &[Device] {
        self.active.get(&flow).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn default_id(&self, flow: Flow) -> Option<&str> {
        self.default_id.get(&flow).and_then(|v| v.as_deref())
    }

    pub fn set_default(&mut self, flow: Flow, id: Option<String>) {
        self.default_id.insert(flow, id);
    }

    pub fn push_stack(&mut self, flow: Flow, key: &str) {
        let stack = self.stacks.entry(flow).or_default();
        stack.retain(|k| k != key);
        stack.push(key.to_string());
    }

    pub fn stack(&self, flow: Flow) -> &[String] {
        self.stacks.get(&flow).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Drop a device from the fallback history (e.g. when a switch to it did not stick).
    pub fn forget(&mut self, flow: Flow, key: &str) {
        if let Some(stack) = self.stacks.get_mut(&flow) {
            stack.retain(|k| k != key);
        }
    }

    fn eligible(device: &Device, config: &Config) -> bool {
        if config.device_rules.get(&device.key).map(|r| r.mode).unwrap_or(RuleMode::Auto) == RuleMode::Ignore {
            return false;
        }
        // HFP endpoints duplicate the A2DP stereo endpoint for playback, so they are
        // hidden for output. For capture they are the actual headset microphone and
        // stay selectable.
        if device.flow == Flow::Output && device.is_hfp() && !config.show_hfp {
            return false;
        }
        true
    }

    fn mode(device: &Device, config: &Config) -> RuleMode {
        config.device_rules.get(&device.key).map(|r| r.mode).unwrap_or(RuleMode::Auto)
    }

    /// Process a fresh snapshot after device events settled. Only transitions between
    /// active and inactive trigger automatic decisions; default-device changes never do.
    pub fn evaluate(&mut self, snapshot: Snapshot, config: &Config, auto_switch: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        for flow in [Flow::Output, Flow::Input] {
            let old_active: Vec<Device> = self.active.get(&flow).cloned().unwrap_or_default();
            let new_active: Vec<Device> = snapshot
                .devices
                .iter()
                .filter(|d| d.flow == flow && d.active)
                .cloned()
                .collect();
            let old_default = self.default_id.get(&flow).cloned().flatten();
            let cur_default = snapshot.defaults.get(&flow).cloned().flatten();

            let old_keys: Vec<&str> = old_active.iter().map(|d| d.key.as_str()).collect();
            let new_keys: Vec<&str> = new_active.iter().map(|d| d.key.as_str()).collect();
            let newly_connected: Vec<Device> = new_active
                .iter()
                .filter(|d| !old_keys.contains(&d.key.as_str()))
                .cloned()
                .collect();
            let disconnected_keys: Vec<String> = old_active
                .iter()
                .filter(|d| !new_keys.contains(&d.key.as_str()))
                .map(|d| d.key.clone())
                .collect();

            // Track active set and the actual OS default before choosing actions.
            let mut next_default = cur_default.clone();
            if auto_switch {
                // 1. Reconnect: remember newly connected eligible devices, then
                //    re-assert a preferred device if one is present.
                for dev in &newly_connected {
                    if Self::eligible(dev, config) && Self::mode(dev, config) != RuleMode::Ignore {
                        self.push_stack(flow, &dev.key);
                    }
                }

                // 2. Disconnect: if the default endpoint went away, fall back through the stack.
                let disconnected_default = match old_default.as_deref() {
                    Some(old_id) => old_active
                        .iter()
                        .find(|d| d.id == old_id)
                        .map(|d| !new_keys.contains(&d.key.as_str()))
                        .unwrap_or(false),
                    None => false,
                };
                if !disconnected_keys.is_empty() && disconnected_default {
                    if let Some(candidate) = self.fallback_candidate(flow, &new_active, config) {
                        if Some(candidate.id.as_str()) != cur_default.as_deref() {
                            next_default = Some(candidate.id.clone());
                            actions.push(Action::Switch { flow, id: candidate.id.clone(), key: candidate.key.clone(), auto: true });
                        }
                    }
                }

                // 3. Newly connected: a connected "prefer" device always wins, otherwise the
                //    newest eligible connected device.
                if !newly_connected.is_empty() {
                    let prefer_candidate = new_active
                        .iter()
                        .rev()
                        .find(|d| Self::eligible(d, config) && Self::mode(d, config) == RuleMode::Prefer)
                        .cloned();
                    let candidate = prefer_candidate.or_else(|| {
                        newly_connected
                            .iter()
                            .rev()
                            .find(|d| Self::eligible(d, config) && Self::mode(d, config) == RuleMode::Auto)
                            .cloned()
                    });
                    if let Some(candidate) = candidate {
                        if Some(candidate.id.as_str()) != cur_default.as_deref() {
                            next_default = Some(candidate.id.clone());
                            actions.push(Action::Switch { flow, id: candidate.id.clone(), key: candidate.key.clone(), auto: true });
                        }
                    }
                }
            } else {
                next_default = cur_default.clone();
            }

            self.active.insert(flow, new_active);
            self.default_id.insert(flow, next_default);
        }
        actions
    }

    fn fallback_candidate(&self, flow: Flow, active: &[Device], config: &Config) -> Option<Device> {
        let stack = self.stacks.get(&flow)?;
        for key in stack.iter().rev() {
            if let Some(dev) = active.iter().find(|d| &d.key == key) {
                if Self::eligible(dev, config) {
                    return Some(dev.clone());
                }
            }
        }
        active
            .iter()
            .rev()
            .find(|d| Self::eligible(d, config) && Self::mode(d, config) == RuleMode::Prefer)
            .cloned()
    }

    /// Record a manual selection. Manual switches never trigger automatic logic.
    pub fn on_manual(&mut self, flow: Flow, key: &str, id: &str) {
        self.push_stack(flow, key);
        self.default_id.insert(flow, Some(id.to_string()));
    }

    /// Devices in cycling order, for hotkeys and menus. Configured order first, then
    /// unknown active devices sorted by name. Ignored devices and hidden HFP endpoints
    /// are omitted.
    pub fn ordered_devices(&self, flow: Flow, config: &Config) -> Vec<Device> {
        let active = self.active.get(&flow).cloned().unwrap_or_default();
        let eligible: Vec<Device> = active
            .into_iter()
            .filter(|d| Self::eligible(d, config))
            .collect();
        let mut result: Vec<Device> = Vec::new();
        for key in config.order(flow) {
            if let Some(dev) = eligible.iter().find(|d| &d.key == key) {
                if !result.iter().any(|r| &r.key == key) {
                    result.push(dev.clone());
                }
            }
        }
        let mut rest: Vec<Device> = eligible
            .into_iter()
            .filter(|d| !result.iter().any(|r| r.key == d.key))
            .collect();
        rest.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        result.extend(rest);
        result
    }

    /// Cycle through the eligible devices in configured order.
    pub fn cycle(&mut self, flow: Flow, config: &Config, delta: i32) -> Option<Device> {
        let devices = self.ordered_devices(flow, config);
        if devices.is_empty() {
            return None;
        }
        let current = self.default_id.get(&flow).cloned().flatten();
        let pos = devices.iter().position(|d| Some(d.id.as_str()) == current.as_deref());
        let len = devices.len() as i32;
        let idx = match pos {
            Some(p) => (p as i32 + delta).rem_euclid(len),
            None => if delta >= 0 { 0 } else { len - 1 },
        } as usize;
        let dev = devices[idx].clone();
        self.on_manual(flow, &dev.key, &dev.id);
        Some(dev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DeviceRule;

    fn dev(key: &str, flow: Flow, enum_name: &str, id: &str) -> Device {
        Device { key: key.into(), id: id.into(), name: key.into(), flow, enumerator: enum_name.into(), active: true, is_default: false }
    }

    fn snap(devices: Vec<Device>, out_default: Option<&str>) -> Snapshot {
        let mut defaults = HashMap::new();
        defaults.insert(Flow::Output, out_default.map(String::from));
        defaults.insert(Flow::Input, None);
        Snapshot { devices, defaults }
    }

    #[test]
    fn connect_switches_and_disconnect_falls_back() {
        let cfg = Config::default();
        let speakers = dev("spk", Flow::Output, "HDAUDIO", "id-spk");
        let bt = dev("bt", Flow::Output, "BTHENUM", "id-bt");
        let mut e = SwitchEngine::new(snap(vec![speakers.clone()], Some("id-spk")));

        // BT headset connects -> switch to it.
        let actions = e.evaluate(snap(vec![speakers.clone(), bt.clone()], Some("id-spk")), &cfg, true);
        assert_eq!(actions, vec![Action::Switch { flow: Flow::Output, id: "id-bt".into(), key: "bt".into(), auto: true }]);

        // BT disconnects -> fall back to speakers from stack.
        let actions = e.evaluate(snap(vec![speakers.clone()], Some("id-bt")), &cfg, true);
        assert_eq!(actions, vec![Action::Switch { flow: Flow::Output, id: "id-spk".into(), key: "spk".into(), auto: true }]);
    }

    #[test]
    fn no_switch_without_transition() {
        let cfg = Config::default();
        let speakers = dev("spk", Flow::Output, "HDAUDIO", "id-spk");
        let mut e = SwitchEngine::new(snap(vec![speakers.clone()], Some("id-spk")));
        let actions = e.evaluate(snap(vec![speakers.clone()], Some("id-spk")), &cfg, true);
        assert!(actions.is_empty());
    }

    #[test]
    fn ignored_and_hidden_hfp_are_skipped() {
        let mut cfg = Config::default();
        cfg.device_rules.insert("hdmi".into(), DeviceRule { mode: RuleMode::Ignore, name: "HDMI".into() });
        let speakers = dev("spk", Flow::Output, "HDAUDIO", "id-spk");
        let hdmi = dev("hdmi", Flow::Output, "HDAUDIO", "id-hdmi");
        let hfp = dev("hfp", Flow::Output, "BTHHFENUM", "id-hfp");
        let mut e = SwitchEngine::new(snap(vec![speakers.clone()], Some("id-spk")));
        let actions = e.evaluate(snap(vec![speakers.clone(), hdmi.clone(), hfp.clone()], Some("id-spk")), &cfg, true);
        assert!(actions.is_empty());
    }

    #[test]
    fn prefer_device_wins_over_new_auto_device() {
        let mut cfg = Config::default();
        cfg.device_rules.insert("bt".into(), DeviceRule { mode: RuleMode::Prefer, name: "BT".into() });
        let speakers = dev("spk", Flow::Output, "HDAUDIO", "id-spk");
        let bt = dev("bt", Flow::Output, "BTHENUM", "id-bt");
        let usb = dev("usb", Flow::Output, "USB", "id-usb");
        let mut e = SwitchEngine::new(snap(vec![speakers.clone()], Some("id-spk")));
        // First connect bt -> prefer wins
        let actions = e.evaluate(snap(vec![speakers.clone(), bt.clone()], Some("id-spk")), &cfg, true);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0], Action::Switch { flow: Flow::Output, id: "id-bt".into(), key: "bt".into(), auto: true });
        // Now usb connects while bt stays connected -> bt prefer keeps default
        let actions = e.evaluate(snap(vec![speakers.clone(), bt.clone(), usb.clone()], Some("id-bt")), &cfg, true);
        assert!(actions.is_empty());
    }

    #[test]
    fn disabled_auto_switch_does_nothing() {
        let cfg = Config::default();
        let speakers = dev("spk", Flow::Output, "HDAUDIO", "id-spk");
        let bt = dev("bt", Flow::Output, "BTHENUM", "id-bt");
        let mut e = SwitchEngine::new(snap(vec![speakers.clone()], Some("id-spk")));
        let actions = e.evaluate(snap(vec![speakers.clone(), bt.clone()], Some("id-spk")), &cfg, false);
        assert!(actions.is_empty());
    }

    #[test]
    fn cycle_wraps_and_skips_ignored() {
        let mut cfg = Config::default();
        let a = dev("a", Flow::Output, "USB", "id-a");
        let b = dev("b", Flow::Output, "USB", "id-b");
        let c = dev("c", Flow::Output, "USB", "id-c");
        cfg.output_order = vec!["c".into(), "a".into(), "b".into()];
        cfg.device_rules.insert("b".into(), DeviceRule { mode: RuleMode::Ignore, name: "B".into() });
        let mut e = SwitchEngine::new(snap(vec![a.clone(), b.clone(), c.clone()], Some("id-c")));
        let next = e.cycle(Flow::Output, &cfg, 1).unwrap();
        assert_eq!(next.key, "a");
        let next = e.cycle(Flow::Output, &cfg, 1).unwrap();
        assert_eq!(next.key, "c");
        let prev = e.cycle(Flow::Output, &cfg, -1).unwrap();
        assert_eq!(prev.key, "a");
    }

    #[test]
    fn manual_selection_shows_in_stack() {
        let mut e = SwitchEngine::default();
        e.on_manual(Flow::Output, "a", "id-a");
        e.on_manual(Flow::Output, "b", "id-b");
        e.on_manual(Flow::Output, "a", "id-a");
        assert_eq!(e.stack(Flow::Output), &["b".to_string(), "a".to_string()]);
    }
}
