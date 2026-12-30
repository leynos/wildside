//! Resolve direct attribute forwarding without expanding arbitrary macros.
//!
//! Only a single, unconditional `($attribute:meta) => { #[$attribute] ... }`
//! arm proves item scope. Ambiguous arms, nested forwarding and qualified
//! invocations retain the scan's conservative inner judgement.

use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use syn::ext::IdentExt;
use syn::parse::{ParseStream, Parser};
use syn::{Ident, ItemMacro, Macro, Token};

use super::attributes::Scope;

/// Definitions visible in textual order. A later unknown definition must
/// shadow an earlier known one, even when its configuration is uncertain.
#[derive(Default)]
pub(super) struct Definitions(Vec<(Ident, Scope)>);

impl Definitions {
    /// Record a definition after its body has been visited.
    pub(super) fn record(&mut self, item: &ItemMacro) {
        let Some(name) = &item.ident else { return };
        if !item.mac.path.is_ident("macro_rules") {
            return;
        }
        let scope = if item.attrs.is_empty() && outer_arm.parse2(item.mac.tokens.clone()).is_ok() {
            Scope::Outer
        } else {
            Scope::Inner
        };
        self.0.push((name.unraw(), scope));
    }

    /// The caller restores this boundary on leaving a module or block.
    pub(super) fn boundary(&self) -> usize {
        self.0.len()
    }

    /// Discard declarations whose textual scope has ended.
    pub(super) fn restore(&mut self, boundary: usize) {
        self.0.truncate(boundary);
    }

    /// Restrict the exemption to the complete, direct meta argument.
    pub(super) fn scope(&self, mac: &Macro) -> Scope {
        let Some(name) = mac.path.get_ident() else {
            return Scope::Inner;
        };
        let name = name.unraw();
        let Some((_, Scope::Outer)) = self.0.iter().rev().find(|(key, _)| *key == name) else {
            return Scope::Inner;
        };
        if syn::parse2::<syn::Meta>(mac.tokens.clone()).is_ok() {
            Scope::Outer
        } else {
            Scope::Inner
        }
    }
}

/// Parse exactly one arm. Parser::parse2 rejects trailing arms and extra
/// matcher arguments, so no attempt to emulate Rust arm selection is needed.
fn outer_arm(input: ParseStream<'_>) -> syn::Result<()> {
    let matcher = input.parse::<Group>()?;
    let parameter = meta_parameter.parse2(matcher.stream())?;
    input.parse::<Token![=>]>()?;
    let body = input.parse::<Group>()?;
    input.parse::<Option<Token![;]>>()?;
    let mut tokens = body.stream().into_iter();
    let (Some(TokenTree::Punct(hash)), Some(TokenTree::Group(attribute))) =
        (tokens.next(), tokens.next())
    else {
        return Err(input.error("expected a direct outer attribute"));
    };
    if hash.as_char() != '#' || attribute.delimiter() != Delimiter::Bracket {
        return Err(input.error("expected # followed by brackets"));
    }
    let argument = metavariable.parse2(attribute.stream())?;
    if parameter != argument || contains_dollar(tokens.collect()) {
        return Err(input.error("expected exactly one use of the matched attribute"));
    }
    Ok(())
}

/// Parse a matcher such as `$attribute:meta`.
fn meta_parameter(input: ParseStream<'_>) -> syn::Result<Ident> {
    let parameter = metavariable(input)?;
    input.parse::<Token![:]>()?;
    if input.parse::<Ident>()? != "meta" {
        return Err(input.error("expected a meta fragment"));
    }
    Ok(parameter)
}

/// Parse the same metavariable syntax in the matcher and transcriber.
fn metavariable(input: ParseStream<'_>) -> syn::Result<Ident> {
    input.parse::<Token![$]>()?;
    input.parse()
}

/// A second use could apply the same expectation to a whole generated module.
fn contains_dollar(tokens: TokenStream) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Punct(mark) => mark.as_char() == '$',
        TokenTree::Group(group) => contains_dollar(group.stream()),
        TokenTree::Ident(_) | TokenTree::Literal(_) => false,
    })
}
