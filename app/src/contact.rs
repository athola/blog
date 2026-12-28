//! Contact form.

use leptos::{
    ev,
    html::{a, button, div, form, input, label, p, textarea},
    prelude::*,
};
use leptos_meta::{Title, TitleProps};

use crate::api::{ContactRequest, contact};
use crate::components::page_head;

/// Renders the /contact route.
pub fn component() -> impl IntoView {
    let message = RwSignal::new(ContactRequest::default());
    let send = Action::new(move |request: &ContactRequest| {
        let request = request.clone();
        async move {
            let sent = contact(request).await.is_ok();
            if sent {
                message.set(ContactRequest::default());
            }
            sent
        }
    });
    let sending = send.pending();
    let sent = send.value();

    (
        Title(TitleProps::builder().text("Contact | Alex Thola").build()),
        page_head::component(
            "Contact",
            "Write to me about Rust consulting, technical review, or speaking. I read every message.",
        ),
        div().class("wrap page").child(
            form()
                .class("form")
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    send.dispatch(message.get_untracked());
                })
                .child((
                    div().class("form-pair").child((
                        field("Name", "name", "text", "name", move |text| {
                            message.update(|m| m.name = text);
                        }, move || message.get().name),
                        field("Email", "email", "email", "email", move |text| {
                            message.update(|m| m.email = text);
                        }, move || message.get().email),
                    )),
                    field("Subject", "subject", "text", "off", move |text| {
                        message.update(|m| m.subject = text);
                    }, move || message.get().subject),
                    label().class("field ui").child((
                        "Message",
                        textarea()
                            .attr("name", "message")
                            .attr("rows", "8")
                            .attr("required", "true")
                            .prop("value", move || message.get().message)
                            .on(ev::input, move |event| {
                                message.update(|m| m.message = event_target_value(&event));
                            }),
                    )),
                    button()
                        .class("button")
                        .attr("type", "submit")
                        .prop("disabled", move || sending.get())
                        .child(move || {
                            if sending.get() {
                                "Sending message"
                            } else {
                                "Send message"
                            }
                        }),
                    div().attr("role", "status").child(move || {
                        let sent = sent.get().filter(|_| !sending.get())?;
                        Some(p().class("notice").child(if sent {
                            "Message sent. I'll reply by email.".into_any()
                        } else {
                            (
                                "Your message wasn't sent, and is still in the form. Check the email address and try again, or reach me on ",
                                a().href("https://www.linkedin.com/in/alexthola")
                                    .class("link")
                                    .child("LinkedIn"),
                                ".",
                            )
                                .into_any()
                        }))
                    }),
                )),
        ),
    )
}

fn field(
    text: &'static str,
    name: &'static str,
    kind: &'static str,
    autocomplete: &'static str,
    on_input: impl Fn(String) + 'static,
    value: impl Fn() -> String + Send + 'static,
) -> impl IntoView {
    label().class("field ui").child((
        text,
        input()
            .attr("name", name)
            .attr("type", kind)
            .attr("autocomplete", autocomplete)
            .attr("required", "true")
            .prop("value", value)
            .on(ev::input, move |event| on_input(event_target_value(&event))),
    ))
}
