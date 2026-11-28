use std::time::{Duration, Instant};

/// Tracks tab activity and decides when inactive background tabs should
/// hibernate (release their WebKit view to free RAM).
pub struct RamManager {
    pub idle_timeout: Duration,
}

impl RamManager {
    pub fn new(idle_timeout_secs: u64) -> Self {
        Self {
            idle_timeout: Duration::from_secs(idle_timeout_secs),
        }
    }

    /// Returns true if a background tab has exceeded the idle timeout and is not yet sleeping.
    pub fn should_hibernate(
        &self,
        is_active: bool,
        is_sleeping: bool,
        is_newtab: bool,
        last_active: Instant,
        now: Instant,
    ) -> bool {
        if is_active || is_sleeping || is_newtab {
            return false;
        }
        now.saturating_duration_since(last_active) >= self.idle_timeout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hibernation_rules() {
        let mgr = RamManager::new(300);
        let start = Instant::now();
        let later = start + Duration::from_secs(301);
        let soon = start + Duration::from_secs(60);

        // Active tab never hibernates
        assert!(!mgr.should_hibernate(true, false, false, start, later));
        // Already sleeping tab does not re-hibernate
        assert!(!mgr.should_hibernate(false, true, false, start, later));
        // New tab page is lightweight, no need to hibernate
        assert!(!mgr.should_hibernate(false, false, true, start, later));
        // Inactive tab before timeout stays awake
        assert!(!mgr.should_hibernate(false, false, false, start, soon));
        // Inactive tab past timeout hibernates
        assert!(mgr.should_hibernate(false, false, false, start, later));
    }
}
