//! [`Slot`] defines how an [`Array`](super::leaf::Array) stores a value.

use std::mem::{ManuallyDrop, MaybeUninit, needs_drop};
use std::ptr::{self, NonNull};

use sdd::AtomicRaw;

use crate::utils::is_known_immutable;

/// Storage of a value that an [`Array`](super::leaf::Array) may bitwise copy to another one.
///
/// Lock-free readers may still use the source of such a copy. Therefore, a value that is not known
/// to be immutable must be shared by all the copies instead of being duplicated.
pub trait Slot: Sized {
    /// Type of the stored value.
    type Val;

    /// Returns `true` if [`Self::drop_in_place`] has any effect.
    fn needs_drop() -> bool;

    /// Initializes the [`Slot`] at `dst` with a bitwise copy of the value.
    ///
    /// `dst` must be valid for writes. The caller must ensure that exactly one of the original and
    /// the [`Slot`] owns the value.
    unsafe fn write_snapshot(val: &Self::Val, dst: *mut Self);

    /// Returns a reference to the value.
    fn get(&self) -> &Self::Val;

    /// Frees the memory allocated by [`Self::write_snapshot`] without dropping the value.
    ///
    /// The [`Slot`] and its copies must never be used afterward.
    unsafe fn dealloc(&mut self);

    /// Drops the value.
    ///
    /// The [`Slot`] and its copies must never be used afterward.
    unsafe fn drop_in_place(&mut self);
}

/// [`Slot`] for user-supplied values.
pub union ValSlot<V> {
    /// The value, if `V` is known to be immutable.
    inline: ManuallyDrop<V>,
    /// Pointer to the value, otherwise.
    shared: NonNull<V>,
}

unsafe impl<V: Send> Send for ValSlot<V> {}
unsafe impl<V: Sync> Sync for ValSlot<V> {}

impl<V> Slot for ValSlot<V> {
    type Val = V;

    #[inline]
    fn needs_drop() -> bool {
        needs_drop::<V>() || !is_known_immutable::<V>()
    }

    #[inline]
    unsafe fn write_snapshot(val: &V, dst: *mut Self) {
        unsafe {
            if is_known_immutable::<V>() {
                ptr::copy_nonoverlapping(val, dst.cast::<V>(), 1);
            } else {
                let shared = NonNull::from(Box::leak(Box::<V>::new_uninit())).cast::<V>();
                ptr::copy_nonoverlapping(val, shared.as_ptr(), 1);
                dst.write(Self { shared });
            }
        }
    }

    #[inline]
    fn get(&self) -> &V {
        unsafe {
            if is_known_immutable::<V>() {
                &self.inline
            } else {
                self.shared.as_ref()
            }
        }
    }

    #[inline]
    unsafe fn dealloc(&mut self) {
        if !is_known_immutable::<V>() {
            drop(unsafe { Box::from_raw(self.shared.cast::<MaybeUninit<V>>().as_ptr()) });
        }
    }

    #[inline]
    unsafe fn drop_in_place(&mut self) {
        unsafe {
            if is_known_immutable::<V>() {
                ManuallyDrop::drop(&mut self.inline);
            } else {
                drop(Box::from_raw(self.shared.as_ptr()));
            }
        }
    }
}

/// Returns a copy of a key for another [`Array`](super::leaf::Array).
///
/// The copy is a clone owned by the other array unless `K` is known to be immutable: in that case,
/// it is a bitwise copy, and the caller must transfer ownership of the key.
#[inline]
pub(super) fn copy_key<K: Clone>(key: &K) -> ManuallyDrop<K> {
    if is_known_immutable::<K>() {
        unsafe { ptr::from_ref(key).cast::<ManuallyDrop<K>>().read() }
    } else {
        ManuallyDrop::new(key.clone())
    }
}

/// Child pointers are only copied when the source is exclusively locked, and do not own the child.
impl<T> Slot for AtomicRaw<T> {
    type Val = Self;

    #[inline]
    fn needs_drop() -> bool {
        false
    }

    #[inline]
    unsafe fn write_snapshot(val: &Self, dst: *mut Self) {
        unsafe {
            ptr::copy_nonoverlapping(val, dst, 1);
        }
    }

    #[inline]
    fn get(&self) -> &Self {
        self
    }

    #[inline]
    unsafe fn dealloc(&mut self) {}

    #[inline]
    unsafe fn drop_in_place(&mut self) {}
}
