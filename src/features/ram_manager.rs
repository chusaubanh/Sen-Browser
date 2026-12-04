use std::time::{Duration, Instant};

/// Windows memory load (percent of physical RAM in use) at which sleeping gets more aggressive:
/// above ~85% the OS starts paging, which hurts every app more than reloading one idle tab.
pub const PRESSURE_LOAD_PCT: u32 = 85;
/// Idle time after which a background tab sleeps under memory pressure (long enough to survive a quick tab flip).
pub const PRESSURE_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Tabs slept per 30 s check under pressure: gradual, so one spike does not wipe every background tab.
pub const PRESSURE_MAX_PER_CHECK: usize = 2;
/// Minimum gap between forced JS garbage collections: GC is not free and rarely helps twice in a row.
pub const GC_MIN_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Everything the sleep decision needs to know about one tab.
pub struct TabFacts {
    pub id: u64,
    pub is_active: bool,
    pub is_sleeping: bool,
    pub is_newtab: bool,
    /// Playing audio / in a call, or holding unsaved form input: sleeping would lose real work.
    pub busy: bool,
    pub idle: Duration,
}

impl TabFacts {
    /// True when the tab may be discarded at all, whatever the timeout.
    pub fn evictable(&self) -> bool {
        !(self.is_active || self.is_sleeping || self.is_newtab || self.busy)
    }
}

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

    /// Ids of tabs to hibernate now. Normally every evictable tab past the idle timeout;
    /// under memory pressure the timeout shrinks and only the least recently used few go.
    pub fn tabs_to_sleep(&self, memory_load: Option<u32>, tabs: &[TabFacts]) -> Vec<u64> {
        let pressure = memory_load.is_some_and(|load| load >= PRESSURE_LOAD_PCT);
        let timeout = if pressure { self.idle_timeout.min(PRESSURE_IDLE_TIMEOUT) } else { self.idle_timeout };
        let mut due: Vec<&TabFacts> = tabs.iter().filter(|t| t.evictable() && t.idle >= timeout).collect();
        if pressure {
            due.sort_by_key(|t| std::cmp::Reverse(t.idle));
            due.truncate(PRESSURE_MAX_PER_CHECK);
        }
        due.into_iter().map(|t| t.id).collect()
    }
}

/// Percent of physical memory in use (GlobalMemoryStatusEx), or None if Windows refuses.
pub fn memory_load_percent() -> Option<u32> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.dwMemoryLoad)
}

/// Rate limiter for the engine garbage collection: true at most once per `GC_MIN_INTERVAL`.
pub fn gc_due(last_gc: &mut Option<Instant>, now: Instant) -> bool {
    if last_gc.is_some_and(|t| now.saturating_duration_since(t) < GC_MIN_INTERVAL) {
        return false;
    }
    *last_gc = Some(now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u64, idle_secs: u64) -> TabFacts {
        TabFacts {
            id,
            is_active: false,
            is_sleeping: false,
            is_newtab: false,
            busy: false,
            idle: Duration::from_secs(idle_secs),
        }
    }

    #[test]
    fn test_hibernation_rules() {
        let mgr = RamManager::new(300);
        let sleep = |t: TabFacts| mgr.tabs_to_sleep(None, &[t]) == vec![1];

        assert!(!sleep(TabFacts { is_active: true, ..tab(1, 301) }));
        assert!(!sleep(TabFacts { is_sleeping: true, ..tab(1, 301) }));
        assert!(!sleep(TabFacts { is_newtab: true, ..tab(1, 301) }));
        assert!(!sleep(tab(1, 60)));
        assert!(sleep(tab(1, 301)));
    }

    #[test]
    fn busy_tabs_never_sleep() {
        let mgr = RamManager::new(300);
        let busy = TabFacts { busy: true, ..tab(1, 10_000) };
        assert!(!busy.evictable());
        assert!(mgr.tabs_to_sleep(None, &[TabFacts { busy: true, ..tab(1, 10_000) }]).is_empty());
        // Not even under heavy memory pressure.
        assert!(mgr.tabs_to_sleep(Some(99), &[busy]).is_empty());
    }

    #[test]
    fn pressure_shortens_timeout_and_picks_lru_first() {
        let mgr = RamManager::new(300);
        let tabs = [tab(1, 100), tab(2, 500), tab(3, 70), tab(4, 61), tab(5, 30)];
        // Normal load: only the tab past 300 s.
        assert_eq!(mgr.tabs_to_sleep(Some(84), &tabs), vec![2]);
        // Pressure: 60 s timeout, two least recently used first.
        assert_eq!(mgr.tabs_to_sleep(Some(85), &tabs), vec![2, 1]);
        // Unknown load behaves like normal load.
        assert_eq!(mgr.tabs_to_sleep(None, &tabs), vec![2]);
        // A user timeout already shorter than the pressure one is kept.
        assert_eq!(RamManager::new(30).tabs_to_sleep(Some(90), &[tab(1, 31)]), vec![1]);
    }

    #[test]
    fn gc_is_rate_limited() {
        let start = Instant::now();
        let mut last = None;
        assert!(gc_due(&mut last, start));
        assert!(!gc_due(&mut last, start + Duration::from_secs(60)));
        assert!(gc_due(&mut last, start + GC_MIN_INTERVAL));
    }
}
