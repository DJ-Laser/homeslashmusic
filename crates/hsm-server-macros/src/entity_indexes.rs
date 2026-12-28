use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, Path, Token, parse::Parse};

struct IndexesArgs {
    store: Path,
    field: Ident,
}

impl Parse for IndexesArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut store = None;
        let mut field = None;

        while !input.is_empty() {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "store" {
                store = Some(input.parse()?);
            } else if key == "field" {
                field = Some(input.parse()?);
            } else {
                return Err(syn::Error::new(key.span(), "expected `store` or `field`"));
            }
            _ = input.parse::<Token![,]>();
        }

        Ok(Self {
            store: store.ok_or_else(|| input.error("missing `store = ...`"))?,
            field: field.unwrap_or_else(|| Ident::new("indexes", proc_macro2::Span::call_site())),
        })
    }
}

pub fn derive_entity_indexes(input: &DeriveInput) -> TokenStream {
    let struct_name = &input.ident;

    let Some(attr) = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("entity_indexes"))
    else {
        return syn::Error::new_spanned(input, "missing #[entity_indexes(store = ...)]")
            .to_compile_error();
    };

    let IndexesArgs { store, field } = match attr.parse_args() {
        Ok(args) => args,
        Err(err) => return err.to_compile_error(),
    };

    let Data::Struct(data_struct) = &input.data else {
        return syn::Error::new_spanned(input, "EntityIndexes only supports structs")
            .to_compile_error();
    };

    let Fields::Named(fields) = &data_struct.fields else {
        return syn::Error::new_spanned(input, "EntityIndexes requires named fields")
            .to_compile_error();
    };

    let mut clears = Vec::new();
    let mut getters = Vec::new();

    for f in &fields.named {
        let ident = f.ident.as_ref().expect(
            "data_struct.fields was confirmed to be Fields::Named, so fields should have a name",
        );
        let ty = &f.ty;

        clears.push(quote! {
            self.#ident.clear();
        });

        getters.push(quote! {
            pub fn #ident<'a>(
                &'a self,
                key: &<#ty as crate::database::store::IndexLookup<'a>>::Key,
            ) -> <#ty as crate::database::store::IndexLookup<'a>>::Output {
                crate::database::store::IndexLookup::lookup(&self.#field.#ident, key)
            }
        });
    }

    quote! {
        impl #struct_name {
            pub fn clear(&mut self) {
                #(#clears)*
            }
        }

        impl #store {
            #(#getters)*
        }
    }
}
