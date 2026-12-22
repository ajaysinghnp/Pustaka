//! Pustaka desktop reader shell.

mod app;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let state = Rc::new(RefCell::new(app::AppState::new()));

    app::wire(&ui, state.clone());
    app::restore_window_geometry(&ui, &state.borrow());

    {
        let mut state = state.borrow_mut();
        app::refresh(&ui, &mut state);
    }

    // One shared timer drives flip animation and viewport tracking.
    let timer = Timer::default();
    let weak = ui.as_weak();
    let timer_state = state.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        if let Some(ui) = weak.upgrade() {
            // A native dialog or another callback may hold the state across a
            // nested event loop; skip this tick instead of panicking.
            if let Ok(mut state) = timer_state.try_borrow_mut() {
                app::tick(&ui, &mut state);
            }
        }
    });

    // The native application menu is rebuilt whenever menu state changes,
    // so keep its About item pointed at the in-app About dialog.
    let about_menu_timer = Timer::default();
    about_menu_timer.start(TimerMode::Repeated, Duration::from_millis(750), || {
        pustaka_platform_desktop::app_menu::ensure_about_menu_link();
    });

    let result = ui.run();
    if let Ok(mut state) = state.try_borrow_mut() {
        app::persist_window_geometry(&ui, &mut state);
        app::persist_state(&mut state);
    }
    drop(about_menu_timer);
    drop(timer);
    result
}
