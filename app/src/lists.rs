//! The lists that several pages show, kept in the browser for one visit.

use leptos::prelude::*;
use serde::{Serialize, de::DeserializeOwned};
use std::{cell::RefCell, thread::LocalKey};

use crate::api::{select_activities, select_post_cards, select_references};
use crate::types::{Activity, PostCard, Reference};

/// A list that has been loaded in this visit.
type Kept<T> = LocalKey<RefCell<Option<Vec<T>>>>;

thread_local! {
    static POSTS: RefCell<Option<Vec<PostCard>>> = const { RefCell::new(None) };
    static PROJECTS: RefCell<Option<Vec<Reference>>> = const { RefCell::new(None) };
    static NOTES: RefCell<Option<Vec<Activity>>> = const { RefCell::new(None) };
}

/// Every published post.
pub fn posts() -> Resource<Result<Vec<PostCard>, ServerFnError>> {
    kept(&POSTS, select_post_cards)
}

/// Every project.
pub fn projects() -> Resource<Result<Vec<Reference>, ServerFnError>> {
    kept(&PROJECTS, select_references)
}

/// The first page of notes.
pub fn notes() -> Resource<Result<Vec<Activity>, ServerFnError>> {
    kept(&NOTES, || select_activities(0))
}

/// A list from the server that the browser asks for once per visit. Going back
/// to a page then finds it as long as it was, so the browser can scroll to where
/// the reader left it.
fn kept<T, F>(list: &'static Kept<T>, load: fn() -> F) -> Resource<Result<Vec<T>, ServerFnError>>
where
    T: Clone + Serialize + DeserializeOwned + Send + Sync + 'static,
    F: Future<Output = Result<Vec<T>, ServerFnError>> + Send + 'static,
{
    let resource = Resource::new_blocking(
        || (),
        move |()| {
            let known = list.with_borrow(Clone::clone);
            async move {
                match known {
                    Some(known) => Ok(known),
                    None => load().await,
                }
            }
        },
    );
    // Effects only run in the browser, so visitors never share a list.
    Effect::new(move |_| {
        if let Some(Ok(loaded)) = resource.get() {
            list.set(Some(loaded));
        }
    });
    resource
}
