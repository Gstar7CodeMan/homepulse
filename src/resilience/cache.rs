//! Bounded, thread-safe in-memory TTL cache.

use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct CacheEntry<V> {
    value: V,
    inserted_at: Instant,
    expires_at: Instant,
}

/// Thread-safe TTL cache with bounded capacity.
#[derive(Debug)]
pub struct TtlCache<V> {
    max_entries: usize,
    entries: RwLock<HashMap<String, CacheEntry<V>>>,
}

impl<V: Clone> TtlCache<V> {
    /// Creates a new [`TtlCache`] capped at `max_entries`.
    #[must_use]
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: RwLock::new(HashMap::new()),
        }
    }

    /// Returns a cloned cached value if present and not expired.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<V> {
        let now = Instant::now();
        let guard = self.entries.read().ok()?;
        let entry = guard.get(key)?;
        if entry.expires_at > now {
            Some(entry.value.clone())
        } else {
            None
        }
    }

    /// Inserts or replaces an entry with the specified TTL.
    pub fn insert(&self, key: String, value: V, ttl: Duration) {
        if ttl.is_zero() {
            return;
        }
        let now = Instant::now();
        if let Ok(mut guard) = self.entries.write() {
            if guard.len() >= self.max_entries && !guard.contains_key(&key) {
                guard.retain(|_, entry| entry.expires_at > now);
                if guard.len() >= self.max_entries {
                    if let Some(oldest_key) = guard
                        .iter()
                        .min_by_key(|(_, entry)| entry.inserted_at)
                        .map(|(k, _)| k.clone())
                    {
                        guard.remove(&oldest_key);
                    }
                }
            }
            guard.insert(
                key,
                CacheEntry {
                    value,
                    inserted_at: now,
                    expires_at: now + ttl,
                },
            );
        }
    }

    /// Returns the number of currently stored entries (including unexpired entries).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.read().map_or(0, |g| g.len())
    }

    /// Returns `true` if the cache contains no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_cached_item_before_expiry() {
        let cache = TtlCache::new(8);
        cache.insert("k1".into(), "val1".to_string(), Duration::from_secs(60));
        assert_eq!(cache.get("k1").as_deref(), Some("val1"));
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn expires_item_after_ttl() {
        let cache = TtlCache::new(8);
        cache.insert("k1".into(), 42_u32, Duration::from_millis(10));
        std::thread::sleep(Duration::from_millis(25));
        assert_eq!(cache.get("k1"), None);
    }

    #[test]
    fn evicts_oldest_entry_when_full() {
        let cache = TtlCache::new(2);
        cache.insert("a".into(), 1, Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
        cache.insert("b".into(), 2, Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
        cache.insert("c".into(), 3, Duration::from_secs(60));
        assert_eq!(cache.len(), 2);
        assert!(cache.get("a").is_none());
        assert_eq!(cache.get("b"), Some(2));
        assert_eq!(cache.get("c"), Some(3));
    }
}
