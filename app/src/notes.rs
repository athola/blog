//! Notes: short posts, plus activity synced from GitHub and X.

use leptos::{
    ev,
    html::{P, a, article, button, div, p},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::api::{ACTIVITIES_PER_PAGE, select_activities};
use crate::components::{date, load_failed, page_head, when_loaded};
use crate::lists;
use crate::types::Activity;

/// Renders the /notes route.
pub fn component() -> impl IntoView {
    // The first page comes with the document; older ones on request.
    let first = lists::notes();
    let older = RwSignal::new(Vec::<Activity>::new());
    let pages_loaded = RwSignal::new(1_usize);
    let last_page_full = RwSignal::new(true);
    let failed = RwSignal::new(false);
    // Says what the button did, and takes the focus when the button goes.
    let outcome = RwSignal::new(String::new());
    let outcome_line = NodeRef::<P>::new();
    let load_older = Action::new(move |page: &usize| {
        let page = *page;
        async move {
            match select_activities(page).await {
                Ok(notes) => {
                    failed.set(false);
                    let more = notes.len() == ACTIVITIES_PER_PAGE;
                    outcome.set(describe(notes.len(), more));
                    last_page_full.set(more);
                    if !more && let Some(line) = outcome_line.get_untracked() {
                        let _ = line.focus();
                    }
                    pages_loaded.set(page + 1);
                    older.update(|list| list.extend(notes));
                }
                Err(_) => failed.set(true),
            }
        }
    });
    let loading = load_older.pending();

    let list = move || {
        first.get().map(|first| match first {
            Err(_) => load_failed("The notes"),
            Ok(notes) if notes.is_empty() => p().child("No notes yet.").into_any(),
            Ok(notes) => {
                let first_page_full = notes.len() == ACTIVITIES_PER_PAGE;
                (
                    div()
                        .class("stack")
                        .child(notes.into_iter().map(row).collect::<Vec<_>>()),
                    div()
                        .class("stack")
                        .child(move || older.get().into_iter().map(row).collect::<Vec<_>>()),
                    p().class("soft")
                        .node_ref(outcome_line)
                        .attr("role", "status")
                        .attr("tabindex", "-1")
                        .child(move || outcome.get()),
                    move || {
                        failed.get().then(|| {
                            p().class("notice")
                                .attr("role", "alert")
                                .child("Older notes didn't load. Try again.")
                        })
                    },
                    move || {
                        (first_page_full && last_page_full.get()).then(|| {
                            button()
                                .class("key")
                                .attr("type", "button")
                                // Not `disabled`, which would drop the focus.
                                .attr("aria-disabled", move || loading.get().to_string())
                                .on(ev::click, move |_| {
                                    if !loading.get_untracked() {
                                        load_older.dispatch(pages_loaded.get_untracked());
                                    }
                                })
                                .child(move || {
                                    if loading.get() {
                                        "Loading older notes"
                                    } else {
                                        "Load older notes"
                                    }
                                })
                        })
                    },
                )
                    .into_any()
            }
        })
    };

    (
        Title(TitleProps::builder().text("Notes | Alex Thola").build()),
        page_head::component(
            "Notes",
            "Short posts and links, along with what I've been doing on GitHub and X.",
        ),
        when_loaded(list),
    )
}

/// What loading older notes brought.
fn describe(count: usize, more: bool) -> String {
    let loaded = match count {
        0 => String::new(),
        1 => "1 older note loaded. ".to_string(),
        _ => format!("{count} older notes loaded. "),
    };
    let rest = if more { "" } else { "That's every note." };
    format!("{loaded}{rest}").trim_end().to_string()
}

/// A note with its date alongside.
pub fn row(note: Activity) -> impl IntoView {
    let created = date::component(&note.created_at, true);
    let origin = note.origin;
    let tags = note.tags.join(", ");
    let source_label = if note.announces_post() {
        "Read the post"
    } else {
        "Source"
    };
    let source = note.source.clone().filter(|_| origin.is_none());
    article().class("entry").child((
        div().child((
            created,
            origin.map(|origin| p().class("soft").child(origin.name())),
        )),
        div().child((
            text(&note),
            (!tags.is_empty()).then(|| p().class("soft").child(tags)),
            source.map(|href| p().child(outbound(href, source_label.to_string()))),
        )),
    ))
}

/// The note itself. Synced activity links to the original.
fn text(note: &Activity) -> AnyView {
    match (note.origin, &note.source) {
        (Some(_), Some(href)) => p()
            .child(outbound(href.clone(), note.text().to_string()))
            .into_any(),
        _ => p().child(note.text().to_string()).into_any(),
    }
}

/// A link to another site.
pub fn outbound(href: String, label: String) -> impl IntoView {
    a().href(href)
        .attr("rel", "noopener noreferrer")
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_older_notes_is_described() {
        assert_eq!(describe(10, true), "10 older notes loaded.");
        assert_eq!(
            describe(1, false),
            "1 older note loaded. That's every note."
        );
        assert_eq!(describe(0, false), "That's every note.");
    }
}
