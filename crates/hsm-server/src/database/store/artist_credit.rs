use std::{fmt::Write as _, slice};

use serde::{Deserialize, Serialize};

use crate::database::store::{ArtistId, IndexKeysRef};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtistCreditItem {
    pub id: Option<ArtistId>,
    pub name: String,
    pub join_phrase: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ArtistCredit {
    Rich(Vec<ArtistCreditItem>),
    Simple {
        text: Option<String>,
        ids: Vec<ArtistId>,
    },
}

impl ArtistCredit {
    pub fn new(text: Option<String>, ids: Vec<ArtistId>) -> Self {
        let Some(text) = text else {
            return Self::Simple { text, ids };
        };

        if ids.len() == 1 {
            return Self::Rich(vec![ArtistCreditItem {
                id: Some(*ids.first().expect("Len > 0")),
                name: text,
                join_phrase: String::new(),
            }]);
        }

        Self::Simple {
            text: Some(text),
            ids,
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = &ArtistId> {
        enum IdsIter<'a> {
            Rich(slice::Iter<'a, ArtistCreditItem>),
            Simple(slice::Iter<'a, ArtistId>),
        }

        impl<'a> Iterator for IdsIter<'a> {
            type Item = &'a ArtistId;

            fn next(&mut self) -> Option<Self::Item> {
                match self {
                    IdsIter::Simple(iter) => iter.next(),
                    IdsIter::Rich(iter) => loop {
                        let item = iter.next()?;

                        if let Some(id) = &item.id {
                            return Some(id);
                        }
                    },
                }
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                match self {
                    IdsIter::Simple(iter) => iter.size_hint(),
                    IdsIter::Rich(iter) => iter.size_hint(),
                }
            }
        }

        match self {
            ArtistCredit::Simple { ids, .. } => IdsIter::Simple(ids.iter()),
            ArtistCredit::Rich(items) => IdsIter::Rich(items.iter()),
        }
    }

    pub fn text(&self) -> Option<String> {
        match self {
            ArtistCredit::Simple { text, .. } => text.clone(),
            ArtistCredit::Rich(items) => {
                let mut text = String::new();
                for item in items {
                    write!(&mut text, "{}{}", item.name, item.join_phrase).ok()?;
                }

                Some(text)
            }
        }
    }
}

impl IndexKeysRef<ArtistId> for ArtistCredit {
    fn for_each_key_ref(&self, f: impl FnMut(&ArtistId)) {
        self.ids().for_each(f);
    }
}

impl From<ArtistCreditItem> for hsm_ipc::ArtistCreditItem {
    fn from(value: ArtistCreditItem) -> Self {
        hsm_ipc::ArtistCreditItem {
            id: value.id.map(Into::into),
            name: value.name,
            join_phrase: value.join_phrase,
        }
    }
}

impl From<ArtistCredit> for Option<hsm_ipc::ArtistCredit> {
    fn from(value: ArtistCredit) -> Self {
        match value {
            ArtistCredit::Rich(artist_credit_items) => {
                if artist_credit_items.is_empty() {
                    return None;
                }

                Some(hsm_ipc::ArtistCredit::Rich(
                    artist_credit_items.into_iter().map(Into::into).collect(),
                ))
            }
            ArtistCredit::Simple { text, ids } => text.map(|text| hsm_ipc::ArtistCredit::Simple {
                text,
                ids: ids.into_iter().map(Into::into).collect(),
            }),
        }
    }
}
