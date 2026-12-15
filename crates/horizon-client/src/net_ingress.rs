//! The network thread's inbox, bounded by the bytes it holds rather than by a
//! packet count.
//!
//! A count-bounded queue cannot tell a 3-byte keep-alive from a chunk the size
//! of the render distance: a server that bursts chunks can pile gigabytes into
//! the queue while the game thread is still drawing a frame, and the count
//! never trips. Here every send states what it costs, so the budget is what the
//! queue actually retains.
//!
//! A producer waiting on a full queue never loses a packet: it waits, and wakes
//! as soon as the game thread takes a turn (or drops the session, which closes
//! the queue and hands the value back instead of blocking forever).

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex},
};

/// Bytes the queue may hold before the producer waits. The same 96 MiB budget
/// upstream uses in `net/ingress.rs`.
pub const BUDGET: usize = 96 << 20;

struct Queue<T> {
    items: VecDeque<(T, usize)>,
    bytes: usize,
    closed: bool,
}

/// Sending half. `Send` but not `Sync`: the network thread is its only user.
pub struct Producer<T> {
    queue: Arc<(Mutex<Queue<T>>, Condvar)>,
    budget: usize,
}

/// Receiving half. One owner per queue, like `std::sync::mpsc::Receiver`.
pub struct Consumer<T> {
    queue: Arc<(Mutex<Queue<T>>, Condvar)>,
}

/// A producer with the value's default cost baked in, so a plain
/// `send(value)` keeps working where a `std::sync::mpsc::Sender` did. Values
/// whose size the caller already knows (a packet's payload) use
/// [`Publisher::send_cost`] instead.
pub struct Publisher<T> {
    inner: Producer<T>,
    charge: fn(&T) -> usize,
}

/// Why a send did not happen. `Pressure`: the queue is at its byte budget.
/// `Closed`: the receiver is gone (the game left the world).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Pressure,
    Closed,
}

/// A refused send, carrying the value back so the caller can decide how to
/// retry it.
#[derive(Debug)]
pub struct Refused<T> {
    pub reason: Refusal,
    pub value: T,
}

impl<T> std::fmt::Display for Refused<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.reason {
            Refusal::Pressure => "incoming queue resource pressure",
            Refusal::Closed => "incoming receiver closed",
        })
    }
}

// `Error` requires `Debug + Display`, and `Refused<T>` only derives `Debug`
// when `T` does — so the bound has to be repeated here.
impl<T: std::fmt::Debug> std::error::Error for Refused<T> {}

/// A queue that holds at most `budget` charged bytes. Both halves share it.
pub fn channel<T>(budget: usize, charge: fn(&T) -> usize) -> (Publisher<T>, Consumer<T>) {
    let queue = Arc::new((
        Mutex::new(Queue { items: VecDeque::new(), bytes: 0, closed: false }),
        Condvar::new(),
    ));
    (
        Publisher {
            inner: Producer { queue: queue.clone(), budget: budget.max(1) },
            charge,
        },
        Consumer { queue },
    )
}

impl<T> Producer<T> {
    /// Queue `value` at `cost` bytes, waiting while the budget is full.
    ///
    /// A value larger than the whole budget still goes through an empty queue:
    /// that is one oversized chunk, and refusing it forever would stall the
    /// connection behind it.
    pub fn send(&self, value: T, cost: usize) -> Result<(), Refused<T>> {
        let cost = cost.max(1);
        let (lock, cvar) = &*self.queue;
        let mut queue = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        loop {
            if queue.closed {
                return Err(Refused { reason: Refusal::Closed, value });
            }
            if queue.items.is_empty() || queue.bytes + cost <= self.budget {
                queue.bytes += cost;
                queue.items.push_back((value, cost));
                cvar.notify_all();
                return Ok(());
            }
            queue = match cvar.wait(queue) {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
        }
    }

    /// The bytes waiting now (diagnostics only).
    pub fn queued_bytes(&self) -> usize {
        let (lock, _) = &*self.queue;
        match lock.lock() {
            Ok(g) => g.bytes,
            Err(poisoned) => poisoned.into_inner().bytes,
        }
    }
}

impl<T> Publisher<T> {
    pub fn send(&self, value: T) -> Result<(), Refused<T>> {
        let cost = (self.charge)(&value);
        self.inner.send(value, cost)
    }

    /// Send a value whose cost the caller already knows (the bytes it was
    /// decoded from), which is what bounds a burst of large packets.
    pub fn send_cost(&self, value: T, cost: usize) -> Result<(), Refused<T>> {
        self.inner.send(value, cost)
    }

    pub fn queued_bytes(&self) -> usize {
        self.inner.queued_bytes()
    }
}

impl<T> Consumer<T> {
    /// Everything queued at the start of this turn. Values sent while it runs
    /// wait for the next turn, so a handler's own replies cannot feed back into
    /// the loop that is handling it.
    pub fn take_turn(&self) -> Vec<T> {
        let (lock, cvar) = &*self.queue;
        let mut queue = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let count = queue.items.len();
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            match queue.items.pop_front() {
                Some((value, cost)) => {
                    queue.bytes = queue.bytes.saturating_sub(cost);
                    out.push(value);
                }
                None => break,
            }
        }
        cvar.notify_all();
        out
    }

    /// One value, if any is queued.
    pub fn try_recv(&self) -> Option<T> {
        let (lock, cvar) = &*self.queue;
        let mut queue = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let popped = queue.items.pop_front();
        if let Some((_, cost)) = &popped {
            queue.bytes = queue.bytes.saturating_sub(*cost);
        }
        drop(queue);
        cvar.notify_all();
        popped.map(|(value, _)| value)
    }

    /// One value, waiting up to `timeout` (tests drive the reader by hand).
    pub fn recv_timeout(&self, timeout: std::time::Duration) -> Option<T> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(value) = self.try_recv() {
                return Some(value);
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return None;
            }
            std::thread::sleep((deadline - now).min(std::time::Duration::from_millis(2)));
        }
    }

    /// Everything queued now, without closing it (the `mpsc` `try_iter`
    /// shape the tests read the inbox with).
    pub fn try_iter(&self) -> std::vec::IntoIter<T> {
        self.take_turn().into_iter()
    }
}

impl<T> Drop for Consumer<T> {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.queue;
        match lock.lock() {
            Ok(mut g) => {
                g.closed = true;
                g.items.clear();
                g.bytes = 0;
            }
            Err(poisoned) => {
                let mut g = poisoned.into_inner();
                g.closed = true;
                g.items.clear();
                g.bytes = 0;
            }
        }
        cvar.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_send_under_budget_returns_at_once() {
        let (tx, rx) = channel(64, |v: &Vec<u8>| v.len());
        tx.send(vec![1, 2, 3]).unwrap();
        assert_eq!(rx.take_turn().len(), 1);
        assert_eq!(tx.queued_bytes(), 0);
    }

    #[test]
    fn the_budget_counts_bytes_not_items() {
        // 16 bytes of budget: one 12-byte value fits, a second one does not.
        let (tx, rx) = channel(16, |v: &Vec<u8>| v.len());
        tx.send(vec![0u8; 12]).unwrap();
        let refused = tx.send(vec![0u8; 12]).unwrap_err();
        assert_eq!(refused.reason, Refusal::Pressure);
        assert_eq!(refused.value.len(), 12);
        rx.take_turn();
        tx.send(vec![0u8; 12]).unwrap();
    }

    #[test]
    fn a_value_larger_than_the_budget_still_goes_through_an_empty_queue() {
        let (tx, rx) = channel(4, |v: &Vec<u8>| v.len());
        tx.send(vec![0u8; 1024]).unwrap();
        assert_eq!(rx.take_turn().len(), 1);
    }

    #[test]
    fn a_closed_receiver_refuses_instead_of_blocking() {
        let (tx, rx) = channel(4, |v: &Vec<u8>| v.len());
        drop(rx);
        let refused = tx.send(Vec::<u8>::new()).unwrap_err();
        assert_eq!(refused.reason, Refusal::Closed);
    }

    #[test]
    fn take_turn_leaves_values_sent_after_it_began_for_the_next_one() {
        let (tx, rx) = channel(1 << 20, |v: &Vec<u8>| v.len());
        tx.send(vec![1]).unwrap();
        let first = rx.take_turn();
        tx.send(vec![2]).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(rx.take_turn(), vec![vec![2]]);
    }

    #[test]
    fn a_stated_cost_is_what_the_budget_measures() {
        // The default charge is 1, so `send` would fit; the stated cost does not.
        let (tx, rx) = channel(10, |_: &u32| 1);
        tx.send_cost(7, 10).unwrap();
        let refused = tx.send(8).unwrap_err();
        assert_eq!(refused.reason, Refusal::Pressure);
        assert_eq!(rx.take_turn(), vec![7]);
    }
}
