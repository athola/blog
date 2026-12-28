//! Nameplate: site title with italic-accent on the surname.
//!
//! Renders "alex *thola*" where the italicized "thola" carries `text-accent`
//! (burgundy in light, lightened-burgundy in dark). The whole element links
//! to the site root.

use leptos::{
    html::{em, span},
    prelude::*,
};
use leptos_router::components::A;

/// Renders the italic-accented site nameplate. The whole nameplate is the
/// home link (`href="/"`). Pieces are placed adjacent (no space) so the
/// wordmark reads as one identifier, `coxeterelement`, with the second
/// half drawn in italic accent.
pub fn component() -> impl IntoView {
    A(leptos_router::components::AProps::builder()
        .href("/")
        .children(ToChildren::to_children(move || {
            span()
                .class("font-display text-2xl sm:text-3xl tracking-tight font-medium text-ink hover:opacity-80 transition-opacity")
                .child((
                    "coxeter",
                    em().class("italic text-accent").child("element"),
                ))
        }))
        .build())
}
