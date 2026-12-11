//! Route attributes for vetted. Use them through `vetted::{get, post, put, patch, delete}`.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::{
    Error, ItemFn, LitInt, LitStr, Token, parenthesized,
    parse::{Parse, ParseStream},
    parse_macro_input,
};

/// `#[get("/path")]`: registers the function as a GET route. See `vetted::routes!`.
#[proc_macro_attribute]
pub fn get(args: TokenStream, item: TokenStream) -> TokenStream {
    route("get", args, item)
}

/// `#[post("/path")]`: registers the function as a POST route. See `vetted::routes!`.
#[proc_macro_attribute]
pub fn post(args: TokenStream, item: TokenStream) -> TokenStream {
    route("post", args, item)
}

/// `#[put("/path")]`: registers the function as a PUT route. See `vetted::routes!`.
#[proc_macro_attribute]
pub fn put(args: TokenStream, item: TokenStream) -> TokenStream {
    route("put", args, item)
}

/// `#[patch("/path")]`: registers the function as a PATCH route. See `vetted::routes!`.
#[proc_macro_attribute]
pub fn patch(args: TokenStream, item: TokenStream) -> TokenStream {
    route("patch", args, item)
}

/// `#[delete("/path")]`: registers the function as a DELETE route. See `vetted::routes!`.
#[proc_macro_attribute]
pub fn delete(args: TokenStream, item: TokenStream) -> TokenStream {
    route("delete", args, item)
}

/// The attribute's arguments: a path, then optionally `responses(404 = "...", ...)`.
struct RouteArgs {
    path: LitStr,
    responses: Vec<(LitInt, LitStr)>,
}

impl Parse for RouteArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let path: LitStr = input.parse()?;
        check_path(&path)?;
        let mut responses = Vec::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            if key != "responses" {
                return Err(Error::new(
                    key.span(),
                    "expected `responses(404 = \"...\")`",
                ));
            }
            let list;
            parenthesized!(list in input);
            while !list.is_empty() {
                let status: LitInt = list.parse()?;
                let code: u16 = status.base10_parse()?;
                if !(100..=599).contains(&code) {
                    return Err(Error::new(
                        status.span(),
                        "an HTTP status is between 100 and 599",
                    ));
                }
                list.parse::<Token![=]>()?;
                responses.push((status, list.parse()?));
                if !list.is_empty() {
                    list.parse::<Token![,]>()?;
                }
            }
        }
        Ok(Self { path, responses })
    }
}

/// Rejects paths axum would refuse at startup, with a hint instead of a panic.
fn check_path(path: &LitStr) -> syn::Result<()> {
    let value = path.value();
    if !value.starts_with('/') {
        return Err(Error::new(path.span(), "a route path starts with `/`"));
    }
    if let Some(segment) = value.split('/').find(|s| s.starts_with(':')) {
        let hint = format!(
            "axum 0.8 writes path parameters as `{{{}}}`, not `{segment}`",
            &segment[1..]
        );
        return Err(Error::new(path.span(), hint));
    }
    Ok(())
}

fn route(method: &str, args: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(args as RouteArgs);
    let function = parse_macro_input!(item as ItemFn);
    if function.sig.asyncness.is_none() {
        let message = "route handlers are `async fn`";
        return Error::new(function.sig.fn_token.span, message)
            .to_compile_error()
            .into();
    }
    let name = &function.sig.ident;
    let vis = &function.vis;
    let method = LitStr::new(method, Span::call_site());
    let path = &args.path;
    let statuses = args.responses.iter().map(|(status, _)| status);
    let descriptions = args.responses.iter().map(|(_, text)| text);
    quote! {
        #function

        #[doc(hidden)]
        #[allow(non_snake_case)]
        #vis mod #name {
            pub const ROUTE: ::vetted::RouteMeta = ::vetted::RouteMeta {
                method: #method,
                path: #path,
                responses: &[#((#statuses, #descriptions)),*],
            };
        }
    }
    .into()
}
