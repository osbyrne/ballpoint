//! Ballpoint: minimal Rust + Rune browser for zero-authority WebAssembly apps.

mod state;
#[cfg(target_os = "macos")]
mod updates;
mod view;

use rune::{App, AppSpec, Tx};
use state::BrowserState;

fn poll(s: &mut BrowserState, dt: f64, _tx: &mut Tx) -> bool {
    let changed = s.tick_active(dt);
    #[cfg(target_os = "macos")]
    if s.updates.poll(&mut s.status_notice, _tx) {
        return true;
    }
    changed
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

fn scene_recursive(s: &mut BrowserState) {
    if let Some(demo) = s
        .demos
        .iter()
        .find(|d| d.name == "Ballpoint (recursive)")
        .cloned()
    {
        s.open_local_path(&demo.path);
        s.tick_active(1.0 / 60.0);
        // Click "Nest Ballpoint" toolbar button at depth 0 -> spawns depth 1
        let (vw, vh) = s.viewport_size;
        s.send_pointer_to_active(
            ballpoint_core::PointerEventKind::Down,
            (vw as f32) * 0.08,
            (vh as f32) * 0.095,
            vw as f32,
            vh as f32,
        );
        s.tick_active(1.0 / 60.0);
        // Press '1' forwarded into depth 1 -> spawns depth 2
        let key_1 = rune::KeyEvent {
            key: rune::Key::Text("1".into()),
            mods: Default::default(),
        };
        s.send_key_to_active(&key_1);
        s.tick_active(1.0 / 60.0);
        // Press '2' forwarded into depth 2 -> spawns Hello Pixels inside depth 2
        let key_2 = rune::KeyEvent {
            key: rune::Key::Text("2".into()),
            mods: Default::default(),
        };
        s.send_key_to_active(&key_2);
        for _ in 0..8 {
            s.tick_active(1.0 / 60.0);
        }
        s.inspector_open = true;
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
            ("recursive", scene_recursive),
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

    #[test]
    fn nests_ballpoint_recursively_and_launches_child_app() {
        let mut state = BrowserState::new();
        scene_recursive(&mut state);
        assert!(state.active_tab().is_running());
        assert_eq!(state.active_tab().title, "Ballpoint (Wasm)");
    }
}
