//! Application-menu integration.
//!
//! On macOS the Slint/winit backend builds the standard application menu
//! (with its own About item) in addition to the menus declared in Slint.
//! That item is not connected to the app's About dialog, so we point it at
//! the Help > About Pustaka entry, which is. The menu is rebuilt whenever
//! menu state changes, so callers re-run [`ensure_about_menu_link`] from a
//! timer.

/// Make the macOS application-menu About item open the app's About dialog.
#[cfg(target_os = "macos")]
pub fn ensure_about_menu_link() {
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};

    fn item_with_title_prefix(
        menu: &NSMenu,
        prefix: &str,
    ) -> Option<Retained<NSMenuItem>> {
        for index in 0..menu.numberOfItems() {
            let item = menu.itemAtIndex(index)?;
            if item.title().to_string().starts_with(prefix) {
                return Some(item);
            }
        }
        None
    }

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(main_menu) = app.mainMenu() else {
        return;
    };
    // The first submenu is the application menu the backend creates.
    let Some(app_item) = main_menu.itemAtIndex(0) else {
        return;
    };
    let Some(app_menu) = app_item.submenu() else {
        return;
    };
    let Some(about_item) = item_with_title_prefix(&app_menu, "About") else {
        return;
    };

    // The Help menu's About entry is already wired to the Slint callback.
    let mut help_about = None;
    for index in 0..main_menu.numberOfItems() {
        let Some(item) = main_menu.itemAtIndex(index) else {
            continue;
        };
        if item.title().to_string() != "Help" {
            continue;
        }
        if let Some(help_menu) = item.submenu() {
            help_about = item_with_title_prefix(&help_menu, "About Pustaka");
        }
        break;
    }
    let Some(help_about) = help_about else {
        return;
    };
    let Some(action) = help_about.action() else {
        return;
    };

    // Forward the application-menu item to the Help item's action so it
    // activates the same Slint menu entry.
    unsafe {
        about_item.setTarget(Some(&help_about));
        about_item.setAction(Some(action));
    }
}

/// No-op on platforms without a separate application menu.
#[cfg(not(target_os = "macos"))]
pub fn ensure_about_menu_link() {}
