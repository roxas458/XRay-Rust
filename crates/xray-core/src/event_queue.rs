//! Bounded FIFO shared by independent engine event producers and consumers.
//! Batches are admitted as a whole; no coalescing or delivery policy is
//! implied by the container. Callers choose their own error/reset semantics.
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueStats {
    pub accepted: u64,
    pub delivered: u64,
    pub rejected: u64,
    pub discarded: u64,
    pub high_water: usize,
    pub pending: usize,
}

pub struct EventQueue<T> {
    events: VecDeque<T>,
    limit: usize,
    stats: QueueStats,
}

impl<T> EventQueue<T> {
    pub fn new(limit: usize) -> Self {
        Self { events: VecDeque::new(), limit, stats: QueueStats::default() }
    }

    pub fn len(&self) -> usize { self.events.len() }
    pub fn is_empty(&self) -> bool { self.events.is_empty() }
    pub fn remaining(&self) -> usize { self.limit - self.len() }
    pub fn stats(&self) -> QueueStats {
        QueueStats { pending: self.len(), ..self.stats }
    }
    pub fn back(&self) -> Option<&T> { self.events.back() }
    pub fn back_mut(&mut self) -> Option<&mut T> { self.events.back_mut() }

    fn record_accept(&mut self, count: usize) {
        self.stats.accepted = self.stats.accepted.saturating_add(count as u64);
        self.stats.high_water = self.stats.high_water.max(self.len());
    }

    pub fn try_push(&mut self, event: T) -> Result<(), T> {
        if self.remaining() == 0 {
            self.stats.rejected = self.stats.rejected.saturating_add(1);
            return Err(event);
        }
        self.events.push_back(event);
        self.record_accept(1);
        Ok(())
    }

    /// Reject a whole batch before cloning anything if there is not enough
    /// room. A caller never observes a partially admitted lifecycle batch.
    pub fn try_extend(&mut self, events: &[T]) -> bool where T: Clone {
        if events.len() > self.remaining() {
            self.stats.rejected = self.stats.rejected.saturating_add(events.len() as u64);
            return false;
        }
        self.events.extend(events.iter().cloned());
        self.record_accept(events.len());
        true
    }

    pub fn pop(&mut self) -> Option<T> {
        let event = self.events.pop_front()?;
        self.stats.delivered = self.stats.delivered.saturating_add(1);
        Some(event)
    }

    /// Remove outstanding work at an explicit lifecycle boundary.
    /// The diagnostic counts survive until reset.
    pub fn clear(&mut self) {
        self.stats.discarded = self.stats.discarded.saturating_add(self.len() as u64);
        self.events.clear();
    }

    pub fn reset(&mut self) {
        self.events.clear();
        self.stats = QueueStats::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_batch_and_backpressure_are_atomic() {
        let mut q = EventQueue::new(4);
        q.try_push(1).unwrap();
        assert!(!q.try_extend(&[2,3,4,5]));
        assert_eq!(q.len(), 1);
        assert!(q.try_extend(&[2,3,4]));
        assert_eq!(q.try_push(9), Err(9));
        assert_eq!((0..4).map(|_|q.pop().unwrap()).collect::<Vec<_>>(), vec![1,2,3,4]);
        assert_eq!(q.stats(), QueueStats { accepted:4, delivered:4, rejected:5, discarded:0, high_water:4, pending:0 });
    }

    #[test]
    fn clearing_and_resetting_have_distinct_diagnostics() {
        let mut q = EventQueue::new(3);
        q.try_extend(&[1,2,3]);
        assert_eq!(q.pop(), Some(1));
        q.clear();
        assert_eq!(q.stats(), QueueStats { accepted:3, delivered:1, discarded:2, high_water:3, ..Default::default() });
        q.try_push(4).unwrap();
        q.reset();
        assert_eq!(q.stats(), QueueStats::default());
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn zero_limit_rejects_nonempty_batches() {
        let mut q = EventQueue::new(0);
        assert!(q.try_extend(&[]));
        assert!(!q.try_extend(&[1]));
        assert_eq!(q.try_push(2),Err(2));
        assert_eq!(q.stats().rejected,2);
        assert!(q.is_empty());
    }

    #[test]
    fn rejected_batch_does_not_clone_payloads() {
        use std::{cell::Cell,rc::Rc};
        struct Probe(Rc<Cell<u32>>);
        impl Clone for Probe {
            fn clone(&self)->Self{self.0.set(self.0.get()+1);Self(self.0.clone())}
        }
        let clones=Rc::new(Cell::new(0));
        let items=[Probe(clones.clone()),Probe(clones.clone())];
        let mut q=EventQueue::new(1);
        assert!(!q.try_extend(&items));
        assert_eq!(clones.get(),0);
        assert!(q.try_extend(&items[..1]));
        assert_eq!(clones.get(),1);
    }

    #[test]
    fn in_place_coalescing_preserves_queue_order() {
        let mut q=EventQueue::new(2);
        q.try_extend(&[1,2]);
        assert_eq!(q.back(),Some(&2));
        *q.back_mut().unwrap()=3;
        assert_eq!(q.pop(),Some(1));
        assert_eq!(q.pop(),Some(3));
        assert_eq!(q.stats().accepted,2);
    }
}
