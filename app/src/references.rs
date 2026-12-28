//! Projects: what each one is, its languages, and its latest activity.

use leptos::{
    html::{article, div, h2, h3, p, span},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::api::{select_project_activities, select_references};
use crate::components::{date, load_failed, page_head};
use crate::notes::outbound;
use crate::types::{Activity, Reference};

/// Renders the /references route.
pub fn component() -> impl IntoView {
    let projects = Resource::new_blocking(|| (), |()| select_references());
    let activities = Resource::new_blocking(
        || (),
        |()| async { select_project_activities().await.unwrap_or_default() },
    );

    let list = move || {
        let mut activities = activities.get()?;
        Some(match projects.get()? {
            Err(_) => load_failed("The projects"),
            Ok(projects) if projects.is_empty() => p().child("No projects yet.").into_any(),
            Ok(projects) => projects
                .into_iter()
                .map(|project| {
                    let recent = activities.remove(&project.url).unwrap_or_default();
                    row(project, recent)
                })
                .collect::<Vec<_>>()
                .into_any(),
        })
    };

    (
        Title(TitleProps::builder().text("Projects | Alex Thola").build()),
        page_head::component(
            "Projects",
            "Things I've built or worked on, mostly fast solutions to network and operating \
             system problems. I also consult on Rust architecture, observability and runtime tuning.",
        ),
        div().class("wrap page").child(Suspense(
            SuspenseProps::builder()
                .fallback(|| p().class("soft").attr("role", "status").child("Loading"))
                .children(TypedChildren::to_children(move || list))
                .build(),
        )),
    )
}

fn row(project: Reference, recent: Vec<Activity>) -> impl IntoView {
    let languages: Vec<(String, u8)> = project
        .tech_stack
        .into_iter()
        .zip(project.teck_stack_percentage)
        .collect();
    let breakdown = languages
        .iter()
        .map(|(name, percent)| format!("{name} {percent}%"))
        .collect::<Vec<_>>()
        .join(", ");

    article().class("project").child((
        h2().child(outbound(project.url, project.title)),
        p().child(project.description),
        div().class("languages").attr("aria-hidden", "true").child(
            languages
                .into_iter()
                .map(|(_, percent)| span().attr("style", format!("flex-grow:{percent}")))
                .collect::<Vec<_>>(),
        ),
        p().class("ui soft").child(breakdown),
        (!recent.is_empty()).then(|| {
            (
                h3().child("Latest activity"),
                div().class("stack-tight").child(
                    recent
                        .into_iter()
                        .map(|activity| {
                            div().class("entry").child((
                                date::component(&activity.created_at, true),
                                p().child(outbound(
                                    activity.source.unwrap_or_default(),
                                    activity.content,
                                )),
                            ))
                        })
                        .collect::<Vec<_>>(),
                ),
            )
        }),
    ))
}
