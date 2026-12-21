//! Shared, deterministic, byte-weighted LRU for engine-owned resource payloads.
//! Limits account for retained payloads, not allocator overhead or handles
//! retained by clients. Insertion never destroys entries on rejected admission.
use std::{borrow::Borrow, collections::BTreeMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub inserts: u64,
    pub bytes: usize,
    pub entries: usize,
}

struct Entry<V> {
    value: V,
    bytes: usize,
    stamp: u64,
}

/// Both lookup and LRU updates use ordered indexes; no linear scan on a hit
/// or on eviction. One key copy is retained in each index.
pub struct BudgetCache<K, V> {
    entries: BTreeMap<K, Entry<V>>,
    order: BTreeMap<u64, K>,
    budget: usize,
    limit: usize,
    used: usize,
    clock: u64,
    stats: CacheStats,
}

impl<K: Ord + Clone, V> BudgetCache<K, V> {
    pub fn new(byte_budget: usize, entry_limit: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            order: BTreeMap::new(),
            budget: byte_budget,
            limit: entry_limit,
            used: 0,
            clock: 0,
            stats: CacheStats::default(),
        }
    }

    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn used_bytes(&self) -> usize { self.used }
    pub fn stats(&self) -> CacheStats {
        CacheStats { bytes: self.used, entries: self.len(), ..self.stats }
    }
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used = 0;
        self.clock = 0;
    }

    /// Inspect without affecting LRU order or diagnostic counters.
    pub fn peek<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where K: Borrow<Q> {
        self.entries.get(key).map(|e| &e.value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(key, entry)| (key, &entry.value))
    }

    fn next_stamp(&mut self) -> u64 {
        // Preserve recency even after the theoretical counter wrap.
        if self.clock == u64::MAX {
            let previous = std::mem::take(&mut self.order);
            self.clock = 0;
            for (_, key) in previous {
                self.clock += 1;
                self.entries.get_mut(&key).expect("LRU index invariant").stamp = self.clock;
                self.order.insert(self.clock, key);
            }
        }
        self.clock += 1;
        self.clock
    }

    pub fn get<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&V>
    where K: Borrow<Q> {
        self.get_mut(key).map(|value| &*value)
    }

    /// Caller may modify the value without changing its charged payload size.
    /// Use insert to replace a value with a different size.
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where K: Borrow<Q> {
        let Some((owned, _)) = self.entries.get_key_value(key) else {
            self.stats.misses = self.stats.misses.saturating_add(1);
            return None;
        };
        let owned = owned.clone();
        let stamp = self.next_stamp();
        let entry = self.entries.get_mut::<K>(&owned).expect("LRU entry invariant");
        self.order.remove(&entry.stamp);
        entry.stamp = stamp;
        self.order.insert(stamp, owned);
        self.stats.hits = self.stats.hits.saturating_add(1);
        Some(&mut entry.value)
    }

    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where K: Borrow<Q> {
        let entry = self.entries.remove(key)?;
        self.order.remove(&entry.stamp);
        self.used -= entry.bytes;
        Some(entry.value)
    }

    fn evict_one(&mut self) {
        let (stamp, key) = self.order.pop_first().expect("nonempty eviction index");
        let entry = self.entries.remove(&key).expect("LRU entry invariant");
        debug_assert_eq!(stamp, entry.stamp);
        self.used -= entry.bytes;
        self.stats.evictions = self.stats.evictions.saturating_add(1);
    }

    /// A zero byte budget or zero entry limit disables retention, including
    /// zero-length payloads; outstanding client handles remain valid.
    pub fn set_limits(&mut self, byte_budget: usize, entry_limit: usize) {
        self.budget = byte_budget;
        self.limit = entry_limit;
        while !self.is_empty() &&
            (self.budget == 0 || self.used > self.budget || self.len() > self.limit)
        {
            self.evict_one();
        }
    }

    /// Reserve room before allocating an expensive resource. This deliberately
    /// releases the previous value for key; it is not a reservation token.
    /// The caller must commit with insert_prepared before another insertion.
    pub fn prepare<Q: Ord + ?Sized>(&mut self, key: &Q, bytes: usize) -> bool
    where K: Borrow<Q> {
        if self.budget == 0 || self.limit == 0 || bytes > self.budget {
            return false;
        }
        self.remove(key);
        while self.used > self.budget - bytes || self.len() >= self.limit {
            self.evict_one();
        }
        true
    }

    /// Store only if admission still fits; no eviction or replacement here.
    pub fn insert_prepared(&mut self, key: K, value: V, bytes: usize) -> bool {
        if self.budget == 0 || self.len() >= self.limit ||
            bytes > self.budget - self.used || self.entries.contains_key(&key)
        {
            return false;
        }
        let stamp = self.next_stamp();
        self.order.insert(stamp, key.clone());
        self.entries.insert(key, Entry { value, bytes, stamp });
        self.used += bytes;
        self.stats.inserts = self.stats.inserts.saturating_add(1);
        true
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) -> bool {
        if !self.prepare::<K>(&key, bytes) { return false; }
        self.insert_prepared(key, value, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn hit_refreshes_recency_and_only_required_entries_are_evicted() {
        let mut c = BudgetCache::new(9, 3);
        for key in ["a", "b", "c"] { assert!(c.insert(key.to_owned(), key, 3)); }
        assert_eq!(c.get("a"), Some(&"a"));
        assert!(c.insert("d".into(), "d", 3));
        assert!(c.peek("b").is_none());
        assert_eq!(c.peek("a"), Some(&"a"));
        assert_eq!(c.peek("c"), Some(&"c"));
        assert_eq!(c.stats(), CacheStats { hits:1, misses:0, evictions:1, inserts:4, bytes:9, entries:3 });
    }

    #[test]
    fn rejected_replacement_is_non_destructive() {
        let mut c = BudgetCache::new(8, 2);
        assert!(c.insert("a", 1, 4));
        assert!(c.insert("b", 2, 4));
        assert!(!c.insert("a", 3, 9));
        assert_eq!(c.peek(&"a"), Some(&1));
        assert_eq!(c.stats().bytes, 8);
        assert_eq!(c.stats().evictions, 0);
    }

    #[test]
    fn replacement_and_removal_account_exactly_once() {
        let mut c = BudgetCache::new(9, 2);
        c.insert("a", 1, 4);
        c.insert("b", 2, 4);
        assert!(c.insert("a", 3, 5));
        assert_eq!(c.remove(&"a"), Some(3));
        assert_eq!(c.remove(&"a"), None);
        assert_eq!(c.used_bytes(), 4);
        assert_eq!(c.order.len(), c.len());
    }

    #[test]
    fn zero_limits_release_even_empty_entries() {
        let mut c = BudgetCache::new(1, 4);
        c.insert(1, (), 0);
        c.insert(2, (), 1);
        c.set_limits(0, 4);
        assert!(c.is_empty());
        assert!(!c.insert(3, (), 0));
        c.set_limits(4, 0);
        assert!(!c.insert(3, (), 0));
        assert_eq!(c.stats().evictions, 2);
    }

    #[test]
    fn borrowed_keys_and_mutation_keep_order_and_weight() {
        let mut c = BudgetCache::new(2, 2);
        c.insert("a".to_owned(), 1, 1);
        c.insert("b".to_owned(), 2, 1);
        *c.get_mut("a").unwrap() = 9;
        assert!(c.get("unknown").is_none());
        c.insert("c".to_owned(), 3, 1);
        assert_eq!(c.peek("a"), Some(&9));
        assert_eq!(c.stats().misses, 1);
        assert_eq!(c.stats().bytes, 2);
    }

    #[test]
    fn shrink_by_entries_preserves_recent_values_and_client_handles() {
        let a = Arc::new([1u8; 4]);
        let mut c = BudgetCache::new(8, 2);
        c.insert(1, a.clone(), 4);
        c.insert(2, Arc::new([2u8; 4]), 4);
        c.set_limits(8, 1);
        assert!(c.peek(&1).is_none());
        assert_eq!(*a, [1;4]);
        assert_eq!(c.used_bytes(), 4);
        c.clear();
        assert_eq!(c.stats().evictions, 1);
        assert_eq!(c.stats().bytes, 0);
    }

    #[test]
    fn stamp_wrap_preserves_recency() {
        let mut c = BudgetCache::new(3, 3);
        for key in 0..3 { c.insert(key, (), 1); }
        c.clock = u64::MAX;
        c.get(&0);
        c.insert(3, (), 1);
        assert!(c.peek(&1).is_none());
        assert!(c.peek(&0).is_some());
        assert_eq!(c.order.len(), 3);
    }

    #[test]
    fn prepared_insertion_checks_capacity_and_duplicate() {
        let mut c = BudgetCache::new(5, 2);
        c.insert("a", 1, 5);
        assert!(!c.prepare(&"a", 6));
        assert_eq!(c.peek(&"a"), Some(&1));
        assert!(c.prepare(&"b", 3));
        assert!(c.insert_prepared("b", 2, 3));
        assert!(!c.insert_prepared("b", 4, 0));
        assert!(!c.insert_prepared("c", 3, 3));
        assert_eq!(c.used_bytes(), 3);
    }

    #[test]
    fn largest_usize_cost_never_overflows() {
        let mut c = BudgetCache::new(usize::MAX, 2);
        assert!(c.insert(0, (), usize::MAX));
        assert!(c.insert(1, (), 1));
        assert_eq!(c.used_bytes(), 1);
        assert!(c.peek(&0).is_none());
    }
}
