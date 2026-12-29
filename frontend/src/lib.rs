//! This crate provides the WebAssembly (WASM) entry point for the frontend
//! of the Leptos application.
//!
//! It is responsible for hydrating the server-rendered HTML, enabling client-side
//! interactivity, and initializing client-side logging.

#[wasm_bindgen::prelude::wasm_bindgen]
/// Hydrates the Leptos application on the client-side.
///
/// This function is the WASM entry point. It initializes `console_log` and
/// `console_error_panic_hook` for debugging, then mounts the main Leptos
/// component (`app::component`) to hydrate the DOM.
pub fn hydrate() {
    use app::component;
    // Readers' consoles only get what went wrong.
    let level = if cfg!(debug_assertions) {
        log::Level::Debug
    } else {
        log::Level::Warn
    };
    _ = console_log::init_with_level(level);
    console_error_panic_hook::set_once();

    leptos::mount::hydrate_body(component);
}
