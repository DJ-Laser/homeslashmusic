use std::{
    collections::{
        HashMap,
        hash_map::{self, Entry},
    },
    hash::Hash,
    marker::PhantomData,
};

use serde::{Deserialize, Serialize};
use slotmap::DenseSlotMap;

#[derive(Debug, Clone, Copy)]
pub enum IndexOperation<Id> {
    Insert(Id),
    Remove(Id),
}

impl<Id> IndexOperation<Id> {
    pub fn insert(id: Id) -> Self {
        Self::Insert(id)
    }

    pub fn remove(id: Id) -> Self {
        Self::Remove(id)
    }

    pub fn id(&self) -> &Id {
        match self {
            IndexOperation::Insert(id) | IndexOperation::Remove(id) => &id,
        }
    }

    pub fn is_insert(&self) -> bool {
        matches!(self, Self::Insert(_))
    }

    pub fn is_remove(&self) -> bool {
        matches!(self, Self::Remove(_))
    }
}

pub trait Indexable<Id, Indexes> {
    fn update_index(&self, indexes: &mut Indexes, operation: IndexOperation<Id>);
}

pub trait IndexKeys<K> {
    /// Consumes `self` and yields owned keys without cloning where possible.
    fn for_each_key(self, f: impl FnMut(K));

    fn map_keys<K2, F>(self, f: F) -> MapIndexKeys<Self, F, K>
    where
        Self: Sized,
        F: FnMut(K) -> K2,
    {
        MapIndexKeys {
            keys: self,
            f,
            _k: PhantomData,
        }
    }
}

pub trait IndexKeysRef<K> {
    /// Borrows `self` and yields references to keys.
    fn for_each_key_ref(&self, f: impl FnMut(&K));
}

impl<K: Clone, T: IndexKeysRef<K> + ?Sized> IndexKeys<K> for &T {
    fn for_each_key(self, mut f: impl FnMut(K)) {
        (*self).for_each_key_ref(|k| f(k.clone()));
    }
}

impl<K, T: IndexKeysRef<K> + ?Sized> IndexKeysRef<K> for &T {
    fn for_each_key_ref(&self, f: impl FnMut(&K)) {
        (**self).for_each_key_ref(f);
    }
}

impl<K, T: IndexKeys<K>> IndexKeys<K> for Vec<T> {
    fn for_each_key(self, mut f: impl FnMut(K)) {
        for item in self {
            item.for_each_key(&mut f);
        }
    }
}

impl<K, T: IndexKeysRef<K>> IndexKeysRef<K> for Vec<T> {
    fn for_each_key_ref(&self, mut f: impl FnMut(&K)) {
        for item in self {
            item.for_each_key_ref(&mut f);
        }
    }
}

impl<K, T: IndexKeys<K>> IndexKeys<K> for Option<T> {
    fn for_each_key(self, f: impl FnMut(K)) {
        if let Some(item) = self {
            item.for_each_key(f);
        }
    }
}

impl<K, T: IndexKeysRef<K>> IndexKeysRef<K> for Option<T> {
    fn for_each_key_ref(&self, f: impl FnMut(&K)) {
        if let Some(item) = self {
            item.for_each_key_ref(f);
        }
    }
}

impl<K, T: IndexKeysRef<K>> IndexKeysRef<K> for [T] {
    fn for_each_key_ref(&self, mut f: impl FnMut(&K)) {
        for item in self {
            item.for_each_key_ref(&mut f);
        }
    }
}

struct SingleIndexKey<K>(K);

impl<K> IndexKeys<K> for SingleIndexKey<K> {
    fn for_each_key(self, mut f: impl FnMut(K)) {
        f(self.0)
    }
}

impl<K> IndexKeysRef<K> for SingleIndexKey<K> {
    fn for_each_key_ref(&self, mut f: impl FnMut(&K)) {
        f(&self.0)
    }
}

pub struct MapIndexKeys<T, F, K> {
    keys: T,
    f: F,
    _k: PhantomData<fn(K)>,
}

impl<K, K2, T, F> IndexKeys<K2> for MapIndexKeys<T, F, K>
where
    T: IndexKeys<K>,
    F: FnMut(K) -> K2,
{
    fn for_each_key(mut self, mut f: impl FnMut(K2)) {
        self.keys.for_each_key(|key| f((self.f)(key)));
    }
}

impl<K, K2, T, F> IndexKeysRef<K2> for MapIndexKeys<T, F, K>
where
    K: Clone,
    T: IndexKeysRef<K>,
    F: Fn(K) -> K2,
{
    fn for_each_key_ref(&self, mut f: impl FnMut(&K2)) {
        self.keys.for_each_key_ref(|key| f(&(self.f)(key.clone())));
    }
}

pub trait IndexContainer {
    type Key;
    type Id;

    fn update_key(&mut self, keys: impl IndexKeys<Self::Key>, operation: IndexOperation<Self::Id>);
    fn is_empty(&self) -> bool;
    fn clear(&mut self);
}

pub trait IndexLookup<'a> {
    type Key;
    type Output;

    fn lookup(&'a self, key: &Self::Key) -> Self::Output;
}

#[derive(Debug, Clone)]
pub struct UniqueIndex<K, Id> {
    map: HashMap<K, Id>,
}

impl<K, Id> Default for UniqueIndex<K, Id> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash, Id: Clone + Eq> IndexContainer for UniqueIndex<K, Id> {
    type Key = K;
    type Id = Id;

    fn update_key(&mut self, keys: impl IndexKeys<K>, operation: IndexOperation<Id>) {
        match operation {
            IndexOperation::Insert(id) => {
                keys.for_each_key(|k| {
                    self.map.insert(k, id.clone());
                });
            }
            IndexOperation::Remove(id) => {
                keys.for_each_key(|k| {
                    if let Entry::Occupied(entry) = self.map.entry(k) {
                        if entry.get() == &id {
                            entry.remove();
                        }
                    }
                });
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn clear(&mut self) {
        self.map.clear();
    }
}

impl<'a, K: Eq + Hash + 'a, Id: Copy + 'a> IndexLookup<'a> for UniqueIndex<K, Id> {
    type Key = K;
    type Output = Option<Id>;

    fn lookup(&'a self, key: &K) -> Option<Id> {
        self.get(key)
    }
}

impl<K: Eq + Hash, Id> UniqueIndex<K, Id> {
    pub fn get_ref(&self, key: &K) -> Option<&Id> {
        self.map.get(key)
    }
}

impl<K: Eq + Hash, Id: Copy> UniqueIndex<K, Id> {
    pub fn get(&self, key: &K) -> Option<Id> {
        self.map.get(key).copied()
    }
}

#[derive(Debug, Clone)]
pub struct MultiIndex<K, Id> {
    map: HashMap<K, Vec<Id>>,
}

impl<K, Id> Default for MultiIndex<K, Id> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash, Id: Clone + Eq> IndexContainer for MultiIndex<K, Id> {
    type Key = K;
    type Id = Id;

    fn update_key(&mut self, keys: impl IndexKeys<K>, operation: IndexOperation<Id>) {
        match operation {
            IndexOperation::Insert(id) => {
                keys.for_each_key(|k| {
                    let list = self.map.entry(k).or_default();
                    if !list.contains(&id) {
                        list.push(id.clone());
                    }
                });
            }
            IndexOperation::Remove(id) => {
                keys.for_each_key(|k| {
                    if let Entry::Occupied(mut entry) = self.map.entry(k) {
                        let list = entry.get_mut();
                        list.retain(|existing| *existing != id);
                        if list.is_empty() {
                            entry.remove();
                        }
                    }
                });
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn clear(&mut self) {
        self.map.clear();
    }
}

impl<'a, K: Eq + Hash + 'a, Id: 'a> IndexLookup<'a> for MultiIndex<K, Id> {
    type Key = K;
    type Output = &'a [Id];

    fn lookup(&'a self, key: &K) -> &'a [Id] {
        self.get(key)
    }
}

impl<K: Eq + Hash, Id> MultiIndex<K, Id> {
    pub fn get(&self, key: &K) -> &[Id] {
        self.map.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut Vec<Id>> {
        self.map.get_mut(key)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        !self.get(key).is_empty()
    }

    pub fn iter(&self) -> hash_map::Iter<K, Vec<Id>> {
        self.map.iter()
    }
}

#[derive(Debug, Clone)]
pub struct MappedIndex<K, C> {
    map: HashMap<K, C>,
}

impl<K, C> Default for MappedIndex<K, C> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
        }
    }
}

impl<K, K2, Id, C> IndexContainer for MappedIndex<K, C>
where
    K: Eq + Hash,
    Id: Clone + Eq,
    C: IndexContainer<Key = K2, Id = Id> + Default,
{
    type Key = (K, K2);
    type Id = Id;

    fn update_key(&mut self, keys: impl IndexKeys<Self::Key>, operation: IndexOperation<Id>) {
        keys.for_each_key(|(k, k2)| match self.map.entry(k) {
            Entry::Occupied(mut entry) => {
                let index = entry.get_mut();
                index.update_key(SingleIndexKey(k2), operation.clone());
                if index.is_empty() {
                    entry.remove();
                }
            }

            Entry::Vacant(entry) => {
                if operation.is_insert() {
                    entry
                        .insert(C::default())
                        .update_key(SingleIndexKey(k2), operation.clone());
                }
            }
        });
    }

    fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn clear(&mut self) {
        self.map.clear();
    }
}

impl<'a, K: Eq + Hash + 'a, C: 'a> IndexLookup<'a> for MappedIndex<K, C> {
    type Key = K;
    type Output = Option<&'a C>;

    fn lookup(&'a self, key: &K) -> Option<&'a C> {
        self.get(key)
    }
}

impl<K: Eq + Hash, C> MappedIndex<K, C> {
    pub fn get(&self, key: &K) -> Option<&C> {
        self.map.get(key)
    }
}

impl<K: Eq + Hash, C: IndexContainer> MappedIndex<K, C> {
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some_and(|container| !container.is_empty())
    }
}

/// A DenseSlotMap wrapper that automatically keeps a secondary index in sync.
/// Insertion, updates, and removal all require a valid index container to update.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityTable<Id: slotmap::Key, T> {
    rows: DenseSlotMap<Id, T>,
}

impl<Id: slotmap::Key, T> Default for EntityTable<Id, T> {
    fn default() -> Self {
        Self {
            rows: DenseSlotMap::default(),
        }
    }
}

impl<Id: slotmap::Key, T> EntityTable<Id, T> {
    pub fn get(&self, id: Id) -> Option<&T> {
        self.rows.get(id)
    }

    pub fn iter(&self) -> slotmap::dense::Iter<'_, Id, T> {
        self.rows.iter()
    }

    pub fn keys(&self) -> slotmap::dense::Keys<'_, Id, T> {
        self.rows.keys()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn insert<Indexes>(&mut self, value: T, indexes: &mut Indexes) -> Id
    where
        T: Indexable<Id, Indexes>,
    {
        self.rows.insert_with_key(|id| {
            value.update_index(indexes, IndexOperation::Insert(id));
            value
        })
    }

    pub fn update<Indexes>(&mut self, id: Id, new_value: T, indexes: &mut Indexes) -> Option<T>
    where
        T: Indexable<Id, Indexes>,
    {
        let old_value = self.rows.get_mut(id)?;
        old_value.update_index(indexes, IndexOperation::Remove(id));
        new_value.update_index(indexes, IndexOperation::Insert(id));

        Some(std::mem::replace(old_value, new_value))
    }

    pub fn update_with<Indexes, R, F>(&mut self, id: Id, f: F, indexes: &mut Indexes) -> Option<R>
    where
        T: Indexable<Id, Indexes>,
        F: FnOnce(&mut T) -> R,
    {
        let value = self.rows.get_mut(id)?;
        value.update_index(indexes, IndexOperation::Remove(id));
        let ret = f(value);
        value.update_index(indexes, IndexOperation::Insert(id));

        Some(ret)
    }

    pub fn remove<Indexes>(&mut self, id: Id, indexes: &mut Indexes) -> Option<T>
    where
        T: Indexable<Id, Indexes>,
    {
        let removed = self.rows.remove(id)?;
        removed.update_index(indexes, IndexOperation::Remove(id));

        Some(removed)
    }

    pub fn reindex_all<Indexes>(&self, indexes: &mut Indexes)
    where
        T: Indexable<Id, Indexes>,
    {
        for (id, item) in &self.rows {
            item.update_index(indexes, IndexOperation::Insert(id));
        }
    }
}

macro_rules! impl_index_keys {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl crate::database::store::IndexKeys<$ty> for $ty {
                fn for_each_key(self, mut f: impl FnMut($ty)) {
                    f(self);
                }
            }

            impl crate::database::store::IndexKeysRef<$ty> for $ty {
                fn for_each_key_ref(&self, mut f: impl FnMut(&$ty)) {
                    f(self);
                }
            }
        )+
    };
}

pub(super) use impl_index_keys;
