use audioswitch_core::audio::spawn_audio_thread;
use audioswitch_core::config::Flow;
fn main() {
    let h = spawn_audio_thread(0);
    match h.snapshot() {
        Ok(s) => {
            for flow in [Flow::Output, Flow::Input] {
                let d = s.defaults.get(&flow).cloned().flatten();
                let name = d.as_deref().and_then(|id| s.devices.iter().find(|x| x.id == id)).map(|x| x.name.clone()).unwrap_or_default();
                println!("{:?} default: {} ({:?})", flow, name, d);
            }
            for d in &s.devices {
                println!("[{:?}] {} | id={} | key={} | enum={} | default={}", d.flow, d.name, d.id, d.key, d.enumerator, d.is_default);
            }
        }
        Err(e) => println!("error: {e}"),
    }
}
