use std::time::{Duration, Instant};

/// Wait briefly after detecting the last system appearance change before
/// querying the host terminal, giving the terminal app time to apply its new
/// palette and coalescing rapid changes into one query.
pub(super) const HOST_THEME_REFRESH_DEBOUNCE: Duration = Duration::from_millis(150);

#[derive(Debug, Default)]
pub(super) struct HostThemeRefreshDebounce {
    deadline: Option<Instant>,
}

impl HostThemeRefreshDebounce {
    pub(super) fn note_change(&mut self, now: Instant) {
        self.deadline = Some(now + HOST_THEME_REFRESH_DEBOUNCE);
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(super) fn take_if_due(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_theme_notifications_coalesce_and_wait_for_quiet_period() {
        let start = Instant::now();
        let mut debounce = HostThemeRefreshDebounce::default();
        assert!(debounce.deadline().is_none());

        debounce.note_change(start);
        assert_eq!(
            debounce.deadline(),
            Some(start + HOST_THEME_REFRESH_DEBOUNCE)
        );
        debounce.note_change(start + Duration::from_millis(100));
        assert_eq!(
            debounce.deadline(),
            Some(start + Duration::from_millis(100) + HOST_THEME_REFRESH_DEBOUNCE)
        );

        assert!(!debounce.take_if_due(start + Duration::from_millis(249)));
        assert!(
            debounce.take_if_due(start + Duration::from_millis(100) + HOST_THEME_REFRESH_DEBOUNCE)
        );
        assert!(debounce.deadline().is_none());
        assert!(!debounce.take_if_due(start + Duration::from_secs(1)));
    }
}
