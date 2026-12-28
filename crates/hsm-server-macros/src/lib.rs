use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod entity_indexes;
mod indexable;

#[proc_macro_derive(EntityIndexes, attributes(entity_indexes))]
pub fn derive_entity_indexes(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    entity_indexes::derive_entity_indexes(&input).into()
}

#[proc_macro_derive(Indexable, attributes(indexable))]
pub fn derive_indexable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    indexable::derive_indexable(&input).into()
}
