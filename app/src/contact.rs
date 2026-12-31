//! Contact form.
//!
//! A plain form that posts to the server function, so it works, and keeps what
//! was typed, before the app has loaded or without it.

use leptos::{
    ev,
    form::ActionForm,
    html::{P, a, button, div, input, label, p, textarea},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};
use leptos_router::hooks::use_query_map;

use crate::api::Contact;
use crate::components::page_head;

/// Renders the /contact route.
pub fn component() -> impl IntoView {
    let send = ServerAction::<Contact>::new();
    // The server leads here once the message is on its way.
    let query = use_query_map();
    let sent = Memo::new(move |_| query.with(|query| query.get("sent").is_some()));
    // The form had the focus, and it is gone once the message is sent.
    let confirmation = NodeRef::<P>::new();
    Effect::new(move |_| {
        if let Some(confirmation) = confirmation.get() {
            let _ = confirmation.focus();
        }
    });

    (
        Title(TitleProps::builder().text("Contact | Alex Thola").build()),
        page_head::component(
            "Contact",
            "Write to me about Rust consulting, technical review, or speaking. I read every message.",
        ),
        move || {
            if sent.get() {
                p().class("notice")
                    .node_ref(confirmation)
                    .attr("role", "status")
                    .attr("tabindex", "-1")
                    .child("Message sent. I'll reply by email.")
                    .into_any()
            } else {
                message_form(send).into_any()
            }
        },
    )
}

fn message_form(send: ServerAction<Contact>) -> impl IntoView {
    let sending = send.pending();
    let result = send.value();
    let fields = (
        div().class("form-pair").child((
            field("Name", "data[name]", "text", "name", 100),
            field("Email", "data[email]", "email", "email", 254),
        )),
        field("Subject", "data[subject]", "text", "off", 200),
        label().class("field").child((
            "Message",
            textarea()
                .attr("name", "data[message]")
                .attr("rows", "8")
                .attr("maxlength", "5000")
                .attr("required", true),
        )),
        // Only programs fill this in, and the server drops what they send.
        div().class("trap").attr("aria-hidden", "true").child(
            input()
                .attr("name", "data[website]")
                .attr("tabindex", "-1")
                .attr("autocomplete", "off"),
        ),
        button()
            .class("key")
            .attr("type", "submit")
            // Not `disabled`, which would drop the focus.
            .attr("aria-disabled", move || sending.get().to_string())
            .on(ev::click, move |event| {
                if sending.get_untracked() {
                    event.prevent_default();
                }
            })
            .child("Send message"),
        div().attr("role", "status").child(move || {
            if sending.get() {
                return Some(p().child("Sending your message").into_any());
            }
            let error = result.get()?.err()?;
            Some(p().class("notice").child(problem(error)).into_any())
        }),
    );
    view! {
        <ActionForm action=send attr:class="form">
            {fields}
        </ActionForm>
    }
}

/// What went wrong and what to do about it.
fn problem(error: ServerFnError) -> impl IntoView {
    match error {
        // The server explains which field it can't accept.
        ServerFnError::Args(reason) => {
            format!("Your message wasn't sent. {reason} Change that and send it again.").into_any()
        }
        _ => (
            "Your message wasn't sent, and it isn't your fault. Try again later, or reach me on ",
            a().href("https://www.linkedin.com/in/alexthola")
                .child("LinkedIn"),
            ".",
        )
            .into_any(),
    }
}

fn field(
    text: &'static str,
    name: &'static str,
    kind: &'static str,
    autocomplete: &'static str,
    longest: usize,
) -> impl IntoView {
    label().class("field").child((
        text,
        input()
            .attr("name", name)
            .attr("type", kind)
            .attr("autocomplete", autocomplete)
            .attr("maxlength", longest)
            .attr("required", true),
    ))
}
