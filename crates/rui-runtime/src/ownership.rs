//! No shared mutable UI state. A stale ID is a recoverable error.
use rui_model::Kind;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT_RUNTIME: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stale;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    index: usize,
    generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormId {
    session: u64,
    key: Key,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DynamicId {
    owner: FormId,
    key: Key,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestId {
    owner: FormId,
    serial: u64,
    revision: u64,
}

struct Slot<T> {
    generation: u64,
    value: Option<T>,
}
struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<usize>,
}
impl<T> Arena<T> {
    fn new() -> Self {
        Self {
            slots: vec![],
            free: vec![],
        }
    }
    fn insert(&mut self, value: T) -> Key {
        if let Some(index) = self.free.pop()
            && let Some(s) = self.slots.get_mut(index)
        {
            s.value = Some(value);
            return Key {
                index,
                generation: s.generation,
            };
        }
        let index = self.slots.len();
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        Key {
            index,
            generation: 0,
        }
    }
    fn slot(&mut self, key: Key) -> Result<&mut Slot<T>, Stale> {
        self.slots
            .get_mut(key.index)
            .filter(|s| s.generation == key.generation && s.value.is_some())
            .ok_or(Stale)
    }
    fn get(&mut self, key: Key) -> Result<&mut T, Stale> {
        self.slot(key)?.value.as_mut().ok_or(Stale)
    }
    fn remove(&mut self, key: Key) -> Result<T, Stale> {
        let s = self.slot(key)?;
        let value = s.value.take().ok_or(Stale)?;
        // Never allow an exhausted generation to wrap into an old identifier.
        if let Some(next) = s.generation.checked_add(1) {
            s.generation = next;
            self.free.push(key.index);
        }
        Ok(value)
    }
}
struct Live {
    nodes: Arena<(Kind, String)>,
    serial: u64,
    request: Option<RequestId>,
}

/// In-process IDs must never be serialized. A new runtime invalidates old handles.
pub struct Runtime {
    session: u64,
    forms: Arena<Live>,
    _ui_thread: PhantomData<Rc<()>>,
}
impl Runtime {
    pub fn new() -> Result<Self, Stale> {
        let session = NEXT_RUNTIME
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |x| x.checked_add(1))
            .map_err(|_| Stale)?;
        Ok(Self {
            session,
            forms: Arena::new(),
            _ui_thread: PhantomData,
        })
    }
    pub fn open(&mut self) -> FormId {
        FormId {
            session: self.session,
            key: self.forms.insert(Live {
                nodes: Arena::new(),
                serial: 0,
                request: None,
            }),
        }
    }
    fn live(&mut self, id: FormId) -> Result<&mut Live, Stale> {
        if self.session != id.session {
            return Err(Stale);
        }
        self.forms.get(id.key)
    }
    pub fn close(&mut self, id: FormId) -> Result<(), Stale> {
        self.live(id)?;
        self.forms.remove(id.key)?;
        Ok(())
    }
    pub fn add(&mut self, owner: FormId, kind: Kind, text: String) -> Result<DynamicId, Stale> {
        Ok(DynamicId {
            owner,
            key: self.live(owner)?.nodes.insert((kind, text)),
        })
    }
    pub fn field(
        &mut self,
        owner: FormId,
        id: DynamicId,
        kind: Kind,
    ) -> Result<&mut String, Stale> {
        if owner != id.owner {
            return Err(Stale);
        }
        let (actual, text) = self.live(owner)?.nodes.get(id.key)?;
        if *actual != kind {
            return Err(Stale);
        }
        Ok(text)
    }
    pub fn remove(&mut self, id: DynamicId) -> Result<(), Stale> {
        self.live(id.owner)?.nodes.remove(id.key)?;
        Ok(())
    }
    /// G0 supports one replaceable request per form. No worker holds a form reference.
    pub fn begin(&mut self, owner: FormId, revision: u64) -> Result<RequestId, Stale> {
        let live = self.live(owner)?;
        live.serial = live.serial.checked_add(1).ok_or(Stale)?;
        let token = RequestId {
            owner,
            serial: live.serial,
            revision,
        };
        live.request = Some(token);
        Ok(token)
    }
    pub fn cancel(&mut self, owner: FormId) -> Result<(), Stale> {
        self.live(owner)?.request = None;
        Ok(())
    }
    pub fn complete(&mut self, token: RequestId, current_revision: u64) -> Result<FormId, Stale> {
        let live = self.live(token.owner)?;
        if live.request != Some(token) {
            return Err(Stale);
        }
        live.request = None;
        if token.revision != current_revision {
            return Err(Stale);
        }
        Ok(token.owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deleted_exhausted_and_cross_owner_ids_fail() -> Result<(), Stale> {
        let mut rt = Runtime::new()?;
        let a = rt.open();
        let b = rt.open();
        let old = rt.add(a, Kind::Button, "old".into())?;
        assert!(rt.field(b, old, Kind::Button).is_err());
        assert!(rt.field(a, old, Kind::Label).is_err());
        rt.remove(old)?;
        let new = rt.add(a, Kind::Button, "new".into())?;
        assert_eq!(new.key.index, old.key.index);
        assert!(rt.field(a, old, Kind::Button).is_err());
        assert_eq!(rt.field(a, new, Kind::Button)?, "new");
        rt.close(a)?;
        let other = rt.open();
        assert_eq!(a.key.index, other.key.index);
        assert!(rt.remove(new).is_err());
        let mut fresh = Runtime::new()?;
        fresh.open();
        assert!(fresh.close(a).is_err());
        let mut arena = Arena::new();
        let key = arena.insert(1);
        arena.slot(key)?.generation = u64::MAX;
        arena.remove(Key {
            generation: u64::MAX,
            ..key
        })?;
        assert_ne!(arena.insert(2).index, key.index);
        Ok(())
    }
    #[test]
    fn out_of_order_cancelled_replayed_and_late_results() -> Result<(), Stale> {
        let mut rt = Runtime::new()?;
        let f = rt.open();
        let old = rt.begin(f, 1)?;
        let new = rt.begin(f, 1)?;
        assert_eq!(rt.complete(old, 1), Err(Stale));
        assert_eq!(rt.complete(new, 1)?, f);
        assert_eq!(rt.complete(new, 1), Err(Stale));
        let changed = rt.begin(f, 1)?;
        assert_eq!(rt.complete(changed, 2), Err(Stale));
        let cancelled = rt.begin(f, 2)?;
        rt.cancel(f)?;
        assert_eq!(rt.complete(cancelled, 2), Err(Stale));
        let late = rt.begin(f, 2)?;
        rt.close(f)?;
        rt.open();
        assert_eq!(rt.complete(late, 2), Err(Stale));
        Ok(())
    }
}
