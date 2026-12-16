//! What the host is to be told, held until GPUI is not in the middle of an update.
//!
//! GPUI's state is entered by one caller at a time. Something that happens inside an update (a
//! buffer was edited, a completion is wanted) cannot be handed to the host there and then: the
//! host would answer by calling back in. So it is posted here, and delivered from a task of its
//! own, between updates, where the host may call whatever it likes.

use std::cell::{Cell, RefCell};

use gpui::ForegroundExecutor;

thread_local! {
    static QUEUE: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `message` once GPUI is between updates. In the order posted.
pub(crate) fn post(executor: &ForegroundExecutor, message: impl FnOnce() + 'static) {
    QUEUE.with(|queue| queue.borrow_mut().push(Box::new(message)));
    if SCHEDULED.replace(true) {
        return;
    }
    executor.spawn(async { deliver() }).detach();
}

/// Delivers what is waiting. Only from outside an update.
pub(crate) fn deliver() {
    SCHEDULED.set(false);
    // A message may post more: those go out in this same turn.
    loop {
        let messages = QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        if messages.is_empty() {
            break;
        }
        for message in messages {
            message();
        }
    }
}
