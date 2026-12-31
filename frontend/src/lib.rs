//! The entry point of the browser build.

/// Takes over the page that the server sent. Called by the script that the
/// server puts in every page.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(app::component);
}
