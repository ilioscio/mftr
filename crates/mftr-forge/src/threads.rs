//! The threads one forge may use. What it makes is the same with any number of them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

static COUNT: AtomicUsize = AtomicUsize::new(4);

/// Let a forge, or a catalog being loaded, use `n` threads, from now on (4 to begin with).
pub fn use_threads(n: usize) {
    COUNT.store(n.max(1), Ordering::Relaxed);
}

/// `work` on each of `items`, shared out among the threads, this one among them.
pub(crate) fn each<T: Send>(items: &mut [T], work: impl Fn(&mut T) + Sync) {
    let helpers = COUNT.load(Ordering::Relaxed).min(items.len()).saturating_sub(1);
    let left = Mutex::new(items.iter_mut());
    let run = || {
        loop {
            // A thread holds the lock only to take the next item.
            let next = left.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(item) = next else { return };
            work(item);
        }
    };
    std::thread::scope(|s| {
        for _ in 0..helpers {
            s.spawn(run);
        }
        run();
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_item_is_worked_on_once() {
        let mut items: Vec<u32> = (0..100).collect();
        super::each(&mut items, |i| *i += 1000);
        assert_eq!(items, (1000..1100).collect::<Vec<_>>());
        super::each(&mut Vec::<u32>::new(), |_| unreachable!());
    }
}
