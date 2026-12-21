#![forbid(unsafe_code)]

mod view;

use rune::AppSpec;

pub use view::view;

pub const TITLE: &str = "Rune Browser";

#[derive(Default)]
pub struct State {
    pub on: bool,
    pub nav: usize,
}

pub fn desktop_spec() -> AppSpec<State> {
    AppSpec::new(TITLE, (960.0, 640.0), State::default, view::view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn shell_renders_toolbar_sidebar_and_switch() {
        let mut rt = Runtime::new(State::default(), view::view, (960.0, 640.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(rt.find("toolbar").is_some());
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("switch").is_some());
        assert!(rt.find("content").is_some());
    }

    #[test]
    fn tapping_the_switch_toggles_state() {
        let mut rt = Runtime::new(State::default(), view::view, (960.0, 640.0), Env::new(true, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("switch").expect("switch");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.on);
    }
}
