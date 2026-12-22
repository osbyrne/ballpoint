//! Ballpoint: minimal Rust + Rune browser for zero-authority WebAssembly apps.

mod state;
mod view;

use rune::{App, AppSpec, Tx};
use state::BrowserState;

fn poll(s: &mut BrowserState, dt: f64, _tx: &mut Tx) -> bool {
    s.tick_active(dt)
}

fn scene_hello(s: &mut BrowserState) {
    if let Some(demo) = s.demos.iter().find(|d| d.name == "Hello Pixels").cloned() {
        s.open_local_path(&demo.path);
        for _ in 0..8 {
            s.tick_active(1.0 / 60.0);
        }
    }
}

fn scene_inspector(s: &mut BrowserState) {
    scene_hello(s);
    if let Some(paint) = s.demos.iter().find(|d| d.name == "Paint Pad").cloned() {
        s.open_new_tab();
        s.open_local_path(&paint.path);
        s.select_tab(0);
    }
    s.inspector_open = true;
}

fn scene_paint(s: &mut BrowserState) {
    if let Some(demo) = s.demos.iter().find(|d| d.name == "Paint Pad").cloned() {
        s.open_local_path(&demo.path);
    }
}

fn main() {
    let spec = AppSpec::<BrowserState> {
        min_size: Some((720.0, 460.0)),
        poll: Some(poll),
        on_key: Some(view::on_global_key),
        scenes: &[
            ("newtab", |_| {}),
            ("hello", scene_hello),
            ("paint", scene_paint),
            ("inspector", scene_inspector),
        ],
        ..AppSpec::new("Ballpoint", (1120.0, 720.0), BrowserState::new, view::view)
    };
    App::new(spec)
        .on_open_files(|s, files, _| {
            for (i, path) in files.iter().enumerate() {
                if i > 0 || s.active_tab().is_running() {
                    s.open_new_tab();
                }
                s.open_local_path(path);
            }
        })
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn opens_tabs_and_loads_local_wasm_module() {
        let env = Env {
            system_dark: true,
            scale: 2.0,
        };
        let mut rt = Runtime::new(BrowserState::new(), view::view, (1120.0, 720.0), env);
        rt.frame(0.0);

        assert_eq!(rt.state.tabs.len(), 1);
        rt.state.open_new_tab();
        assert_eq!(rt.state.tabs.len(), 2);

        if let Some(demo) = rt.state.demos.first().cloned() {
            rt.state.open_local_path(&demo.path);
            rt.frame(1.0 / 60.0);
            assert!(rt.state.active_tab().is_running());
            assert!(rt.state.active_tab().short_hash().is_some());
        }
    }
}
