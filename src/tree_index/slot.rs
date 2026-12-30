//! This module defines how entries survive a leaf split while lock-free readers may still use the
//! old copies of them.

use std::mem::ManuallyDrop;
use std::ptr;

use crate::utils::is_known_immutable;

/// Owns a value that stays observable through all the bitwise copies of the [`ValSlot`].
///
/// A value that is not known to be immutable is never relocated: only the pointer to it is copied.
pub union ValSlot<V> {
    /// The value, if `V` is known to be immutable.
    inline: ManuallyDrop<V>,
    /// Pointer to the value allocated by [`Box`], otherwise.
    shared: *mut V,
}

impl<V> ValSlot<V> {
    /// Creates a new [`ValSlot`].
    #[inline]
    pub(super) fn new(val: V) -> Self {
        if is_known_immutable::<V>() {
            Self {
                inline: ManuallyDrop::new(val),
            }
        } else {
            #[cfg(all(test, not(feature = "loom")))]
            crate::tests::unit_tests::emulate_panic();

            Self {
                shared: Box::into_raw(Box::new(val)),
            }
        }
    }

    /// Returns a reference to the value.
    #[inline]
    pub(super) fn get(&self) -> &V {
        unsafe {
            if is_known_immutable::<V>() {
                &self.inline
            } else {
                &*self.shared
            }
        }
    }

    /// Returns the value.
    #[inline]
    pub(super) fn into_inner(self) -> V {
        let mut this = ManuallyDrop::new(self);
        unsafe {
            if is_known_immutable::<V>() {
                ManuallyDrop::take(&mut this.inline)
            } else {
                *Box::from_raw(this.shared)
            }
        }
    }
}

impl<V> Drop for ValSlot<V> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            if is_known_immutable::<V>() {
                ManuallyDrop::drop(&mut self.inline);
            } else {
                drop(Box::from_raw(self.shared));
            }
        }
    }
}

unsafe impl<V: Send> Send for ValSlot<V> {}
unsafe impl<V: Sync> Sync for ValSlot<V> {}

/// Copies a key to a new location without invalidating the original.
///
/// The copy is a clone unless `K` is known to be immutable: in that case, it is a bitwise copy, and
/// only one of the two must be dropped.
#[inline]
pub(super) fn copy_key<K: Clone>(key: &K) -> ManuallyDrop<K> {
    if is_known_immutable::<K>() {
        unsafe { ptr::from_ref(key).cast::<ManuallyDrop<K>>().read() }
    } else {
        ManuallyDrop::new(key.clone())
    }
}
