//! Memoization utilities for the textarea component.
//!
//! This module contains a bounded, hash-keyed LRU cache for memoizing
//! soft-wrapped lines. The `MemoizedWrap` struct provides the wrapping
//! entrypoint used by `textarea::Model` to compute visual sub-lines for a given
//! logical line and width. Results are cached to avoid repeated recomputation
//! while navigating without growing memory without bound in long-running TUIs.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::marker::PhantomData;
use unicode_width::UnicodeWidthChar;

/// A trait for objects that can provide a hash for memoization.
/// This matches the Go Hasher interface.
pub trait Hasher {
    /// Returns a stable hash key representing the object's state for caching.
    fn hash_key(&self) -> String;
}

/// Entry in the memoization cache.
#[derive(Debug, Clone)]
struct CacheEntry<T> {
    value: T,
    access_order: u64,
}

/// Generic memoization cache with O(1) amortized LRU eviction policy.
///
/// Uses lazy deletion in `eviction_queue`: hits and updates append a new
/// `(key, access_order)` token instead of scanning and removing old tokens, and
/// stale entries are discarded on eviction or periodic compaction.
#[derive(Debug)]
pub struct MemoCache<H, T>
where
    H: Hasher + Clone,
    T: Clone,
{
    capacity: usize,
    cache: HashMap<String, CacheEntry<T>>,
    access_counter: u64,
    eviction_queue: VecDeque<(String, u64)>,
    _phantom: PhantomData<H>,
}

impl<H, T> MemoCache<H, T>
where
    H: Hasher + Clone,
    T: Clone,
{
    /// Create a new memoization cache with the given capacity.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            cache: HashMap::new(),
            access_counter: 0,
            eviction_queue: VecDeque::new(),
            _phantom: PhantomData,
        }
    }

    /// Get the capacity of the cache.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Get the current size of the cache.
    pub fn size(&self) -> usize {
        self.cache.len()
    }

    /// Get a value from the cache.
    pub fn get(&mut self, hashable: &H) -> Option<T> {
        if self.capacity == 0 {
            return None;
        }
        let key = hashable.hash_key();

        let (value, order) = {
            let entry = self.cache.get_mut(&key)?;
            self.access_counter = self.access_counter.wrapping_add(1);
            let order = self.access_counter;
            entry.access_order = order;
            (entry.value.clone(), order)
        };

        self.eviction_queue.push_back((key, order));
        self.maybe_compact_queue();
        Some(value)
    }

    /// Set a value in the cache.
    pub fn set(&mut self, hashable: &H, value: T) {
        if self.capacity == 0 {
            return;
        }
        let key = hashable.hash_key();

        if let Some(entry) = self.cache.get_mut(&key) {
            self.access_counter = self.access_counter.wrapping_add(1);
            let order = self.access_counter;
            entry.value = value;
            entry.access_order = order;
            self.eviction_queue.push_back((key, order));
            self.maybe_compact_queue();
            return;
        }

        while self.cache.len() >= self.capacity {
            if !self.evict_lru() {
                break;
            }
        }

        self.access_counter = self.access_counter.wrapping_add(1);
        let order = self.access_counter;
        self.cache.insert(
            key.clone(),
            CacheEntry {
                value,
                access_order: order,
            },
        );
        self.eviction_queue.push_back((key, order));
        self.maybe_compact_queue();
    }

    /// Evict the least recently used live item. Returns `false` if the queue is empty.
    fn evict_lru(&mut self) -> bool {
        while let Some((lru_key, ord)) = self.eviction_queue.pop_front() {
            if self
                .cache
                .get(&lru_key)
                .is_some_and(|e| e.access_order == ord)
            {
                self.cache.remove(&lru_key);
                return true;
            }
        }
        false
    }

    /// Discard stale tokens when the lazy-deletion queue grows beyond 2x capacity.
    fn maybe_compact_queue(&mut self) {
        let limit = self.capacity.saturating_mul(2).max(16);
        if self.eviction_queue.len() <= limit {
            return;
        }
        let cache = &self.cache;
        self.eviction_queue
            .retain(|(k, ord)| cache.get(k).is_some_and(|e| e.access_order == *ord));
        if self.eviction_queue.capacity() > limit.saturating_mul(2) {
            self.eviction_queue.shrink_to(limit);
        }
    }

    /// Clear the cache.
    pub fn clear(&mut self) {
        self.cache.clear();
        self.eviction_queue.clear();
        self.access_counter = 0;
        if self.cache.capacity() > 256 {
            self.cache.shrink_to_fit();
        }
        if self.eviction_queue.capacity() > 256 {
            self.eviction_queue.shrink_to_fit();
        }
    }
}

/// Line input for text wrapping, implementing Hasher trait.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Line {
    /// Characters comprising the line to wrap.
    pub runes: Vec<char>,
    /// Target wrap width in columns.
    pub width: usize,
}

impl Hasher for Line {
    fn hash_key(&self) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher as StdHasher};

        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }
}

/// Default maximum number of cached wrapped lines.
const DEFAULT_WRAP_CACHE_CAPACITY: usize = 10_000;

/// Bounded, LRU-evicting memoized text wrapping cache.
#[derive(Debug)]
pub struct MemoizedWrap {
    cache: MemoCache<Line, Vec<Vec<char>>>,
}

impl MemoizedWrap {
    /// Create a new memoized wrapper with default capacity.
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_WRAP_CACHE_CAPACITY)
    }

    /// Create a new memoized wrapper with specified capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            cache: MemoCache::new(capacity),
        }
    }

    /// Get memoized wrapped text.
    pub fn wrap(&mut self, runes: &[char], width: usize) -> Vec<Vec<char>> {
        let line = Line {
            runes: runes.to_vec(),
            width,
        };

        if let Some(cached) = self.cache.get(&line) {
            return cached;
        }

        let wrapped = self.do_wrap(runes, width);
        self.cache.set(&line, wrapped.clone());
        wrapped
    }

    /// Wrap text lines (port of Go wrap function).
    fn do_wrap(&self, runes: &[char], width: usize) -> Vec<Vec<char>> {
        let mut lines = vec![Vec::new()];
        let mut word = Vec::new();
        let mut row = 0;
        let mut spaces = 0;

        // Word wrap the runes
        for &r in runes {
            if r.is_whitespace() {
                spaces += 1;
            } else {
                word.push(r);
            }

            if spaces > 0 {
                let current_line_width = self.line_width(&lines[row]);
                let word_width = self.line_width(&word);

                if current_line_width + word_width + spaces > width {
                    row += 1;
                    lines.push(Vec::new());
                    lines[row].extend_from_slice(&word);
                    lines[row].extend(std::iter::repeat_n(' ', spaces));
                    spaces = 0;
                    word.clear();
                } else {
                    lines[row].extend_from_slice(&word);
                    lines[row].extend(std::iter::repeat_n(' ', spaces));
                    spaces = 0;
                    word.clear();
                }
            } else {
                // If the last character is double-width, check if we can add it
                let last_char_width = word
                    .last()
                    .map(|&ch| UnicodeWidthChar::width(ch).unwrap_or(0))
                    .unwrap_or(0);
                let word_width = self.line_width(&word);

                if word_width + last_char_width > width {
                    // Move to next line if current line has content
                    if !lines[row].is_empty() {
                        row += 1;
                        lines.push(Vec::new());
                    }
                    lines[row].extend_from_slice(&word);
                    word.clear();
                }
            }
        }

        // Handle remaining word and spaces
        let current_line_width = self.line_width(&lines[row]);
        let word_width = self.line_width(&word);

        if current_line_width + word_width + spaces >= width {
            lines.push(Vec::new());
            lines[row + 1].extend_from_slice(&word);
            // Add trailing space for soft-wrapped lines
            spaces += 1;
            lines[row + 1].extend(std::iter::repeat_n(' ', spaces));
        } else {
            lines[row].extend_from_slice(&word);
            spaces += 1;
            lines[row].extend(std::iter::repeat_n(' ', spaces));
        }

        lines
    }

    /// Calculate the display width of a line.
    fn line_width(&self, line: &[char]) -> usize {
        line.iter()
            .map(|&ch| UnicodeWidthChar::width(ch).unwrap_or(0))
            .sum()
    }

    /// Clear the memoization cache.
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    /// Get cache capacity.
    pub fn capacity(&self) -> usize {
        self.cache.capacity()
    }

    /// Get current cache size.
    pub fn size(&self) -> usize {
        self.cache.size()
    }
}

impl Default for MemoizedWrap {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for MemoizedWrap {
    fn clone(&self) -> Self {
        // Create an empty cache with the same capacity.
        Self::with_capacity(self.capacity())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct TestKey(&'static str);

    impl Hasher for TestKey {
        fn hash_key(&self) -> String {
            self.0.to_string()
        }
    }

    #[test]
    fn memoized_wrap_respects_capacity_and_evicts() {
        let mut wrap = MemoizedWrap::with_capacity(32);
        assert_eq!(wrap.capacity(), 32);

        for i in 0..500 {
            let text: Vec<char> = format!("line number {i} with some words").chars().collect();
            let _ = wrap.wrap(&text, 20);
        }

        assert_eq!(wrap.size(), 32);
        assert_eq!(wrap.capacity(), 32);

        wrap.clear_cache();
        assert_eq!(wrap.size(), 0);
    }

    #[test]
    fn memoized_wrap_zero_capacity_does_not_retain_entries() {
        let mut wrap = MemoizedWrap::with_capacity(0);
        assert_eq!(wrap.capacity(), 0);

        let text: Vec<char> = "hello world".chars().collect();
        let out = wrap.wrap(&text, 20);
        assert!(!out.is_empty());
        assert_eq!(wrap.size(), 0);
    }

    #[test]
    fn memo_cache_lru_order_and_queue_compaction() {
        let mut cache = MemoCache::new(2);
        cache.set(&TestKey("a"), 1);
        cache.set(&TestKey("b"), 2);

        // Repeatedly hit "a" so it becomes MRU and triggers queue compaction.
        for _ in 0..100 {
            assert_eq!(cache.get(&TestKey("a")), Some(1));
        }
        assert!(cache.eviction_queue.len() <= 16);

        // Inserting "c" must evict "b" (LRU), not "a".
        cache.set(&TestKey("c"), 3);
        assert_eq!(cache.size(), 2);
        assert_eq!(cache.get(&TestKey("b")), None);
        assert_eq!(cache.get(&TestKey("a")), Some(1));
        assert_eq!(cache.get(&TestKey("c")), Some(3));
    }
}
