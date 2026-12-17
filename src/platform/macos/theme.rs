//! macOS system appearance change detection.
//!
//! Terminals that implement the color-scheme report mode (2031) tell Herdr when
//! the host appearance changes. Apple Terminal.app does not send `?997` or focus
//! events, so without another trigger the client never re-queries its OSC 10/11
//! palette after a system Light/Dark switch.
//!
//! macOS only delivers `AppleInterfaceThemeChangedNotification` to processes
//! that are running an AppKit application event loop. A terminal client does not
//! own that loop, so instead poll the global `AppleInterfaceStyle` preference,
//! which changes with the system appearance.

use std::ffi::{c_char, c_void};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use crate::terminal_theme::HostAppearance;

const HOST_APPEARANCE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    #[link_name = "kCFPreferencesAnyApplication"]
    static CF_PREFERENCES_ANY_APPLICATION: *const c_void;
    #[link_name = "kCFPreferencesCurrentUser"]
    static CF_PREFERENCES_CURRENT_USER: *const c_void;
    #[link_name = "kCFPreferencesAnyHost"]
    static CF_PREFERENCES_ANY_HOST: *const c_void;
    fn CFPreferencesAppSynchronize(application_id: *const c_void) -> u8;
    fn CFPreferencesCopyValue(
        key: *const c_void,
        application_id: *const c_void,
        user_name: *const c_void,
        host_name: *const c_void,
    ) -> *const c_void;
    fn CFStringCreateWithCString(
        allocator: *const c_void,
        value: *const c_char,
        encoding: u32,
    ) -> *const c_void;
    fn CFEqual(left: *const c_void, right: *const c_void) -> u8;
    fn CFRelease(value: *const c_void);
}

fn read_host_system_appearance() -> HostAppearance {
    // SAFETY: all CoreFoundation objects are checked for null and released
    // before returning; the preference lookup reads the global domain only.
    unsafe {
        let key = CFStringCreateWithCString(
            std::ptr::null(),
            c"AppleInterfaceStyle".as_ptr(),
            CF_STRING_ENCODING_UTF8,
        );
        if key.is_null() {
            return HostAppearance::Light;
        }
        let dark =
            CFStringCreateWithCString(std::ptr::null(), c"Dark".as_ptr(), CF_STRING_ENCODING_UTF8);
        if dark.is_null() {
            CFRelease(key);
            return HostAppearance::Light;
        }
        let _ = CFPreferencesAppSynchronize(CF_PREFERENCES_ANY_APPLICATION);
        let value = CFPreferencesCopyValue(
            key,
            CF_PREFERENCES_ANY_APPLICATION,
            CF_PREFERENCES_CURRENT_USER,
            CF_PREFERENCES_ANY_HOST,
        );
        let is_dark = !value.is_null() && CFEqual(value, dark) != 0;
        if !value.is_null() {
            CFRelease(value);
        }
        CFRelease(dark);
        CFRelease(key);
        if is_dark {
            HostAppearance::Dark
        } else {
            HostAppearance::Light
        }
    }
}

fn appearance_changed(previous: &mut HostAppearance, current: HostAppearance) -> bool {
    if *previous == current {
        return false;
    }
    *previous = current;
    true
}

pub(crate) fn monitor_host_theme_changes(
    sender: UnboundedSender<()>,
) -> Option<tokio::task::JoinHandle<()>> {
    Some(tokio::spawn(async move {
        let mut last = read_host_system_appearance();
        loop {
            tokio::time::sleep(HOST_APPEARANCE_POLL_INTERVAL).await;
            let current = read_host_system_appearance();
            if !appearance_changed(&mut last, current) {
                continue;
            }
            if sender.send(()).is_err() {
                break;
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_poll_reports_only_changes() {
        let mut last = HostAppearance::Light;
        assert!(!appearance_changed(&mut last, HostAppearance::Light));
        assert_eq!(last, HostAppearance::Light);

        assert!(appearance_changed(&mut last, HostAppearance::Dark));
        assert_eq!(last, HostAppearance::Dark);
        assert!(!appearance_changed(&mut last, HostAppearance::Dark));

        assert!(appearance_changed(&mut last, HostAppearance::Light));
        assert_eq!(last, HostAppearance::Light);
    }
}
