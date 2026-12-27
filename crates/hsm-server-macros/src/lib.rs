use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Expr, Fields, Ident, Path, Token, parse::Parse, parse_macro_input};

struct StructArgs {
    id: Path,
    indexes: Path,
}

impl Parse for StructArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut id = None;
        let mut indexes = None;
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if key == "id" {
                if id.is_some() {
                    return Err(syn::Error::new(key.span(), "expected only one `id`"));
                }

                id = Some(input.parse()?);
            } else if key == "indexes" {
                if indexes.is_some() {
                    return Err(syn::Error::new(key.span(), "expected only one `indexes`"));
                }

                indexes = Some(input.parse()?);
            } else {
                return Err(syn::Error::new(key.span(), "expected `id` or `indexes`"));
            }
            _ = input.parse::<Token![,]>();
        }

        Ok(Self {
            id: id.ok_or_else(|| input.error("missing `id = ...`"))?,
            indexes: indexes.ok_or_else(|| input.error("missing `indexes = ...`"))?,
        })
    }
}

enum FieldIndexType {
    IndexContainer(Ident),
    Custom(Path),
}

struct FieldArgs {
    index_type: FieldIndexType,
    via: Option<Expr>,
}

impl Parse for FieldArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let key: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        let index_type = if key == "container" {
            FieldIndexType::IndexContainer(input.parse()?)
        } else if key == "custom" {
            FieldIndexType::Custom(input.parse()?)
        } else {
            return Err(syn::Error::new(
                key.span(),
                "expected `container` or `custom`",
            ));
        };

        let mut via = None;
        if input.parse::<Token![,]>().is_ok() && !input.is_empty() {
            let via_key = input.parse::<Ident>()?;
            if via_key != "via" {
                return Err(syn::Error::new(via_key.span(), "expacted `via`"));
            }

            input.parse::<Token![=]>()?;
            via = Some(input.parse()?);
        }

        Ok(Self { index_type, via })
    }
}

#[proc_macro_derive(Indexable, attributes(indexable))]
pub fn derive_indexable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let entity_struct = &input.ident;

    let Some(struct_attr) = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("indexable"))
    else {
        return syn::Error::new_spanned(&input, "missing #[indexable(id = ..., indexes = ...)]")
            .to_compile_error()
            .into();
    };

    let StructArgs { id, indexes } = match struct_attr.parse_args() {
        Ok(args) => args,
        Err(err) => return err.to_compile_error().into(),
    };

    let Data::Struct(data_struct) = &input.data else {
        return syn::Error::new_spanned(&input, "derive(Indexable) only supports structs")
            .to_compile_error()
            .into();
    };

    let Fields::Named(fields) = &data_struct.fields else {
        return syn::Error::new_spanned(&input, "derive(Indexable) requires named fields")
            .to_compile_error()
            .into();
    };

    let mut updates = Vec::new();

    for field in &fields.named {
        let field_ident = field.ident.as_ref().expect(
            "data_struct.fields was confirmed to be Fields::Named, so fields should have a name",
        );
        for attr in &field.attrs {
            if !attr.path().is_ident("indexable") {
                continue;
            }

            let FieldArgs { index_type, via } = match attr.parse_args() {
                Ok(args) => args,
                Err(err) => return err.to_compile_error().into(),
            };

            let index_key_expr = if let Some(via_expr) = via {
                quote! { (#via_expr)(&self.#field_ident) }
            } else {
                quote! { &self.#field_ident }
            };

            match index_type {
                FieldIndexType::IndexContainer(idx_field) => {
                    updates.push(quote! {
                        indexes.#idx_field.update_key(#index_key_expr, operation);
                    });
                }
                FieldIndexType::Custom(custom_fn) => {
                    updates.push(quote! {
                        #custom_fn(#index_key_expr, indexes, operation);
                    });
                }
            }
        }
    }

    quote! {
        impl crate::database::store::tables::Indexable<#id, #indexes> for #entity_struct {
            fn update_index(&self, indexes: &mut #indexes, operation: crate::database::store::IndexOperation<#id>) {
                use crate::database::store::IndexContainer as _;

                #(#updates)*
            }
        }
    }
    .into()
}
