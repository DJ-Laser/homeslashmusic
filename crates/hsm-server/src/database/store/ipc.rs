use slotmap::Key as _;

use crate::database::store::{
    AlbumId, ArtistCredit, ArtistCreditItem, ArtistId, PlaylistId, SongId, TrackGroupId, TrackId,
};

macro_rules! key_ipc_impls {
    ($name:ident) => {
        impl From<hsm_ipc::$name> for $name {
            fn from(value: hsm_ipc::$name) -> Self {
                slotmap::KeyData::from_ffi(value.0).into()
            }
        }

        impl From<$name> for hsm_ipc::$name {
            fn from(value: $name) -> Self {
                hsm_ipc::$name(value.data().as_ffi())
            }
        }
    };
}

key_ipc_impls!(TrackId);
key_ipc_impls!(TrackGroupId);
key_ipc_impls!(SongId);
key_ipc_impls!(AlbumId);
key_ipc_impls!(ArtistId);
key_ipc_impls!(PlaylistId);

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
            ArtistCredit::Rich(artist_credit_items) => Some(hsm_ipc::ArtistCredit::Rich(
                artist_credit_items.into_iter().map(Into::into).collect(),
            )),
            ArtistCredit::Simple { text, ids } => text.map(|text| hsm_ipc::ArtistCredit::Simple {
                text,
                ids: ids.into_iter().map(Into::into).collect(),
            }),
        }
    }
}
