//! [`RangeCopies`]: copies of a range of a store's entries, from either
//! end, a few at a time, with no latch held between calls.
//!
//! Each end copies up to [`RangeCopies::BATCH`] entries at a time by a scan
//! that starts past what it handed out last, and ends before what the other
//! end handed out last. It hands a copy out only if the other end hasn't
//! handed it, or anything past it, out since. So, as a scan does, it hands
//! out what other threads insert ahead of it, and nothing twice.
//!
//! Each end keeps the buffer of its last copy and reuses it for the next
//! batch, so stepping through a long range does not allocate a fresh batch
//! buffer for every batch.

use core::fmt;
use core::iter::FusedIterator;
use core::ops::{Bound, ControlFlow};
use std::vec::Vec;

use bbtree::{Allocator, NodeConfig};

use crate::store::BBTreeStore;

/// A copied entry: its key and value.
type Entry = (Vec<u8>, Vec<u8>);

/// Copies of the entries of a range of a [`BBTreeStore`], in key order from
/// the front, in reverse from the back, from [`BBTreeStore::range`].
pub struct RangeCopies<'s, A: Allocator + Clone, C: NodeConfig> {
    store: &'s BBTreeStore<A, C>,
    /// Where the front goes on: past what it handed out last, or the
    /// range's start.
    start: Bound<Vec<u8>>,
    /// Where the back goes on, as `start` for the front.
    end: Bound<Vec<u8>>,
    /// Entries the front copied ahead, the next one last.
    front: Vec<Entry>,
    /// Entries the back copied ahead, the next one last.
    back: Vec<Entry>,
}

impl<'s, A: Allocator + Clone, C: NodeConfig> RangeCopies<'s, A, C> {
    /// The most entries a copy takes.
    const BATCH: usize = 16;

    /// Copies of `store`'s entries between `start` and `end`, which a scan
    /// checked.
    pub(crate) fn new(
        store: &'s BBTreeStore<A, C>,
        start: Bound<Vec<u8>>,
        end: Bound<Vec<u8>>,
    ) -> Self {
        Self {
            store,
            start,
            end,
            front: Vec::new(),
            back: Vec::new(),
        }
    }

    /// Whether no key lies between `start` and `end`.
    fn is_empty(start: &Bound<Vec<u8>>, end: &Bound<Vec<u8>>) -> bool {
        match (start, end) {
            (Bound::Included(start), Bound::Included(end)) => start > end,
            (
                Bound::Included(start) | Bound::Excluded(start),
                Bound::Included(end) | Bound::Excluded(end),
            ) => start >= end,
            _ => false,
        }
    }

    /// The bounds `start` and `end`, as slices.
    fn bounds<'a>(
        start: &'a Bound<Vec<u8>>,
        end: &'a Bound<Vec<u8>>,
    ) -> (Bound<&'a [u8]>, Bound<&'a [u8]>) {
        (
            start.as_ref().map(Vec::as_slice),
            end.as_ref().map(Vec::as_slice),
        )
    }

    /// Copies up to a batch of entries between `start` and `end` from the
    /// front if `ascending`, else from the back, the next one last, into
    /// `copied`, keeping its allocation for the next batch.
    fn copy_into(
        store: &'s BBTreeStore<A, C>,
        start: &Bound<Vec<u8>>,
        end: &Bound<Vec<u8>>,
        copied: &mut Vec<Entry>,
        ascending: bool,
    ) {
        copied.clear();
        if Self::is_empty(start, end) {
            return;
        }
        let bounds = Self::bounds(start, end);
        {
            let mut take = |key: &[u8], value: &[u8]| {
                copied.push((key.to_vec(), value.to_vec()));
                if copied.len() == Self::BATCH {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            if ascending {
                store.scan::<[u8], ()>(bounds, &mut take);
            } else {
                store.scan_rev::<[u8], ()>(bounds, &mut take);
            }
        }
        copied.reverse();
    }

    /// Whether `key` still lies between the ends: the other end may have
    /// handed it out, or one past it, since the copy.
    fn lies_between(&self, key: &[u8]) -> bool {
        let after_start = match &self.start {
            Bound::Included(start) => key >= start.as_slice(),
            Bound::Excluded(start) => key > start.as_slice(),
            Bound::Unbounded => true,
        };
        let before_end = match &self.end {
            Bound::Included(end) => key <= end.as_slice(),
            Bound::Excluded(end) => key < end.as_slice(),
            Bound::Unbounded => true,
        };
        after_start && before_end
    }

    /// Stops both ends: they meet.
    fn finish(&mut self) -> Option<Entry> {
        self.front.clear();
        self.back.clear();
        self.start = Bound::Excluded(Vec::new());
        self.end = Bound::Excluded(Vec::new());
        None
    }
}

impl<A: Allocator + Clone, C: NodeConfig> Iterator for RangeCopies<'_, A, C> {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        if self.front.is_empty() {
            Self::copy_into(self.store, &self.start, &self.end, &mut self.front, true);
        }
        let Some(entry) = self.front.pop() else {
            return self.finish();
        };
        if !self.lies_between(&entry.0) {
            return self.finish();
        }
        self.start = Bound::Excluded(entry.0.clone());
        Some(entry)
    }
}

impl<A: Allocator + Clone, C: NodeConfig> DoubleEndedIterator for RangeCopies<'_, A, C> {
    fn next_back(&mut self) -> Option<Entry> {
        if self.back.is_empty() {
            Self::copy_into(self.store, &self.start, &self.end, &mut self.back, false);
        }
        let Some(entry) = self.back.pop() else {
            return self.finish();
        };
        if !self.lies_between(&entry.0) {
            return self.finish();
        }
        self.end = Bound::Excluded(entry.0.clone());
        Some(entry)
    }
}

impl<A: Allocator + Clone, C: NodeConfig> FusedIterator for RangeCopies<'_, A, C> {}

impl<A: Allocator + Clone, C: NodeConfig> fmt::Debug for RangeCopies<'_, A, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RangeCopies").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use crate::BBTreeStore;

    fn store_with(count: u32) -> BBTreeStore {
        let store = BBTreeStore::new();
        for n in 0..count {
            let bytes = n.to_be_bytes();
            store.insert(&bytes, &bytes).unwrap();
        }
        store
    }

    #[test]
    fn range_batches_reuse_buffers() {
        let store = store_with(64);

        let mut copies = store.range::<[u8], _>(..);
        assert_eq!(copies.next().unwrap().0, 0u32.to_be_bytes());
        let front_capacity = copies.front.capacity();
        assert!(front_capacity > 0);
        let mut count = 1;
        for (key, value) in copies.by_ref() {
            assert_eq!(key, value);
            assert_eq!(
                u32::from_be_bytes(key.as_slice().try_into().unwrap()),
                count
            );
            count += 1;
        }
        assert_eq!(count, 64);
        assert_eq!(copies.front.capacity(), front_capacity);

        let mut copies = store.range::<[u8], _>(..);
        assert_eq!(copies.next_back().unwrap().0, 63u32.to_be_bytes());
        let back_capacity = copies.back.capacity();
        assert!(back_capacity > 0);
        let mut count = 1;
        for (key, value) in copies.by_ref().rev() {
            assert_eq!(key, value);
            assert_eq!(
                u32::from_be_bytes(key.as_slice().try_into().unwrap()),
                63 - count
            );
            count += 1;
        }
        assert_eq!(count, 64);
        assert_eq!(copies.back.capacity(), back_capacity);
    }
}
