//! Notes: short posts, plus activity synced from GitHub and X.

use leptos::{
    ev,
    html::{a, article, button, div, p},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::api::{ACTIVITIES_PER_PAGE, select_activities};
use crate::components::{date, load_failed, page_head};
use crate::types::Activity;

/// Renders the /notes route.
pub fn component() -> impl IntoView {
    // The first page comes with the document; older ones on request.
    let first = Resource::new_blocking(|| (), |()| select_activities(0));
    let older = RwSignal::new(Vec::<Activity>::new());
    let pages_loaded = RwSignal::new(1_usize);
    let last_page_full = RwSignal::new(true);
    let failed = RwSignal::new(false);
    let load_older = Action::new(move |page: &usize| {
        let page = *page;
        async move {
            match select_activities(page).await {
                Ok(notes) => {
                    failed.set(false);
                    last_page_full.set(notes.len() == ACTIVITIES_PER_PAGE);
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
                        .class("stack mt-11 empty:hidden")
                        .child(move || older.get().into_iter().map(row).collect::<Vec<_>>()),
                    move || {
                        failed.get().then(|| {
                            p().class("notice more")
                                .attr("role", "alert")
                                .child("Older notes didn't load. Try again.")
                        })
                    },
                    move || {
                        (first_page_full && last_page_full.get()).then(|| {
                            button()
                                .class("button more")
                                .attr("type", "button")
                                .prop("disabled", move || loading.get())
                                .on(ev::click, move |_| {
                                    load_older.dispatch(pages_loaded.get_untracked());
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
        div().class("wrap page").child(Suspense(
            SuspenseProps::builder()
                .fallback(|| p().class("soft").attr("role", "status").child("Loading"))
                .children(TypedChildren::to_children(move || list))
                .build(),
        )),
    )
}

/// A note with its date alongside.
fn row(note: Activity) -> impl IntoView {
    let created = date::component(&note.created_at, true);
    let origin = note.origin();
    let tags = note.tags.join(", ");
    let source_label = if note.announces_post() {
        "Read the post"
    } else {
        "Source"
    };
    let source = note.source.clone().filter(|_| origin.is_none());
    article().class("entry").child((
        div().class("aside").child((
            created,
            origin.map(|origin| p().class("ui soft").child(origin)),
        )),
        div().child((
            text(&note),
            (!tags.is_empty()).then(|| p().class("ui soft mt-1").child(tags)),
            source.map(|href| {
                p().class("ui mt-1")
                    .child(outbound(href, source_label.to_string()))
            }),
        )),
    ))
}

/// A note in a narrow column, date first.
pub fn brief(note: Activity) -> impl IntoView {
    let origin = note.origin().map(|origin| format!(" on {origin}"));
    article().child((
        text(&note),
        p().class("ui soft")
            .child((date::component(&note.created_at, true), origin)),
    ))
}

/// The note itself. Synced activity links to the original.
fn text(note: &Activity) -> AnyView {
    match (note.origin(), &note.source) {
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
        .class("link")
        .child(label)
}
