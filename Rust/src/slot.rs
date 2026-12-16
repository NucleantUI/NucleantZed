//! A place for one callback that GPUI hands the platform, which may be called while it is being
//! replaced or withdrawn.

use std::cell::{Cell, RefCell};

/// One optional value, taken out for the length of a call into it.
///
/// A callback GPUI registers can, while it runs, register its replacement or withdraw itself. So
/// the value is moved out before it is called, and put back afterwards only if nothing touched the
/// slot in between.
pub(crate) struct Slot<T> {
    value: RefCell<Option<T>>,
    changes: Cell<u64>,
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self {
            value: RefCell::new(None),
            changes: Cell::new(0),
        }
    }
}

impl<T> Slot<T> {
    pub(crate) fn set(&self, value: T) {
        self.changes.set(self.changes.get().wrapping_add(1));
        let previous = self.value.replace(Some(value));
        drop(previous);
    }

    pub(crate) fn take(&self) -> Option<T> {
        self.changes.set(self.changes.get().wrapping_add(1));
        self.value.borrow_mut().take()
    }

    /// Calls `body` with the value, if there is one and it is not already in a call.
    pub(crate) fn with<R>(&self, body: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut value = self.value.borrow_mut().take()?;
        let changes = self.changes.get();
        let result = body(&mut value);
        if self.changes.get() == changes {
            let previous = self.value.replace(Some(value));
            drop(previous);
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::Slot;

    #[test]
    fn a_value_is_back_after_a_call() {
        let slot = Slot::default();
        slot.set(1);
        assert_eq!(slot.with(|value| *value + 1), Some(2));
        assert_eq!(slot.with(|value| *value), Some(1));
    }

    #[test]
    fn a_value_in_a_call_is_not_entered_again() {
        let slot = Slot::default();
        slot.set(1);
        slot.with(|_| assert!(slot.with(|_| ()).is_none()));
    }

    #[test]
    fn a_replacement_made_during_a_call_stays() {
        let slot = Slot::default();
        slot.set(1);
        slot.with(|_| slot.set(2));
        assert_eq!(slot.take(), Some(2));
    }

    #[test]
    fn a_value_withdrawn_during_a_call_stays_gone() {
        let slot = Slot::default();
        slot.set(1);
        slot.with(|_| assert!(slot.take().is_none()));
        assert!(slot.with(|_| ()).is_none());
    }
}
