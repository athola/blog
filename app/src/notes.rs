//! Notes (microblog) page: replaces the prior /activity route.
//!
//! Layout:
//!   1. Page title in italic display ("notes")
//!   2. Subtitle in mono uppercase
//!   3. Note list. Notes show date, content, tags and an optional source
//!      link; activity synced from GitHub or X is one link to the original
//!   4. Load-more pagination (preserved from original /activity)
//!
//! Design migration: the previous bg-gray-800/text-blue-400 palette is
//! replaced with token-driven paper-2/accent. Tag chips (gray-700) become
//! inline middot-separated mono kickers.

use leptos::{
    ev,
    html::{a, button, div, h1, p, section, span},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::api::{ACTIVITIES_PER_PAGE, select_activities};
use crate::types::Activity;

/// Renders the /notes route.
pub fn component() -> impl IntoView {
    let all_notes = RwSignal::new(Vec::<Activity>::new());
    let current_page = RwSignal::new(0usize);
    let is_loading = RwSignal::new(false);
    let has_more = RwSignal::new(true);

    let page_resource = Resource::new(
        move || current_page.get(),
        |page| async move { select_activities(page).await },
    );

    Effect::new(move |_| match page_resource.get() {
        Some(Ok(new_notes)) => {
            if new_notes.len() < ACTIVITIES_PER_PAGE {
                has_more.set(false);
            }
            if !new_notes.is_empty() {
                all_notes.update(|list| list.extend(new_notes));
            }
            is_loading.set(false);
        }
        Some(Err(e)) => {
            leptos::logging::error!("Failed to fetch notes: {:?}", e);
            is_loading.set(false);
            has_more.set(false);
        }
        None => {}
    });

    let load_more = move || {
        if !is_loading.get() && has_more.get() {
            is_loading.set(true);
            current_page.update(|p| *p += 1);
        }
    };

    div().class("flex flex-col gap-12").child((
        Title(
            TitleProps::builder()
                .text("Notes | Alex Thola")
                .build(),
        ),
        // Page header
        section().class("flex flex-col gap-3").child((
            h1().class("font-display italic text-4xl sm:text-5xl font-medium text-ink leading-tight tracking-tight")
                .child("notes"),
            p().class("font-mono text-[11px] uppercase tracking-[0.08em] text-ink-3")
                .child("short-form notes, links, and activity from elsewhere"),
        )),
        // Note list
        section().attr("aria-label", "notes").class("flex flex-col").child(
            move || {
                let notes = all_notes.get();
                if notes.is_empty() && !has_more.get() {
                    return div()
                        .class("font-mono text-xs uppercase tracking-[0.08em] text-ink-3 py-8 text-center")
                        .child("No notes yet.")
                        .into_any();
                }
                div().class("flex flex-col").child(
                    notes
                        .into_iter()
                        .map(render_note_row)
                        .collect::<Vec<_>>(),
                ).into_any()
            },
        ),
        // Pagination footer
        div().class("pt-4 flex justify-center font-mono text-[11px] uppercase tracking-[0.08em]").child(
            move || {
                if is_loading.get() {
                    span().class("text-ink-3").child("loading…").into_any()
                } else if has_more.get() {
                    button()
                        .on(ev::click, move |_| load_more())
                        .class("text-ink-3 hover:text-accent border-b border-transparent hover:border-accent transition-colors cursor-pointer")
                        .child("load more →")
                        .into_any()
                } else if all_notes.get().is_empty() {
                    ().into_any()
                } else {
                    span().class("text-ink-4").child("you've reached the end.").into_any()
                }
            },
        ),
    ))
}

/// Notes show their text and an optional source link. Activity synced from
/// another site is one link to the original.
fn render_note_row(note: Activity) -> impl IntoView {
    let origin = note.origin();
    let date = note.created_at.date().to_string();
    let kicker = origin.map_or_else(|| date.clone(), |origin| format!("{origin} · {date}"));
    let tag_line = note
        .tags
        .iter()
        .map(|t| format!("#{t}"))
        .collect::<Vec<_>>()
        .join(" · ");
    let outbound = |href: String| {
        a().href(href)
            .attr("target", "_blank")
            .attr("rel", "noopener noreferrer")
    };

    let (body, source) = match (origin, note.source) {
        (Some(_), Some(href)) => (
            outbound(href)
                .class("text-ink-2 text-base leading-relaxed hover:text-accent transition-colors")
                .child(note.content)
                .into_any(),
            None,
        ),
        (_, source) => (
            p().class("text-ink text-base leading-relaxed")
                .child(note.content)
                .into_any(),
            source,
        ),
    };

    div().class("py-6 border-b border-rule-soft last:border-b-0 flex flex-col gap-2").child((
        p().class("font-mono text-[11px] uppercase tracking-[0.08em] text-ink-3")
            .child(kicker),
        body,
        (!tag_line.is_empty()).then(|| {
            p().class("font-mono text-[11px] uppercase tracking-[0.08em] text-ink-3")
                .child(tag_line)
        }),
        source.map(|href| {
            outbound(href)
                .class("font-mono text-[11px] uppercase tracking-[0.08em] text-accent hover:opacity-80 transition-opacity self-start")
                .child("source")
        }),
    ))
}
