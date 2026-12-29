//! Root system figures, the site's one kind of illustration.
//!
//! The drawings are files in `public/figures/`, computed and checked by
//! [`drawing`]. Pages show them with `<use>`, so they take the page's colors and
//! the browser fetches each file once.

use leptos::{
    ev,
    html::{button, div, p, small, span, strong},
    prelude::*,
};

#[cfg(test)]
mod drawing;

/// A root system, and the drawing of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub name: &'static str,
    /// How many roots it has.
    pub points: usize,
    /// Turns that bring a point back to where it started: the Coxeter number.
    pub steps: usize,
}

const fn figure(name: &'static str, points: usize, steps: usize) -> Figure {
    Figure {
        name,
        points,
        steps,
    }
}

pub const E8: Figure = figure("E8", 240, 30);

/// Every figure there is a file for.
pub const ALL: [Figure; 14] = [
    figure("A3", 12, 4),
    figure("A4", 20, 5),
    figure("A5", 30, 6),
    figure("A6", 42, 7),
    figure("A7", 56, 8),
    figure("A8", 72, 9),
    figure("D4", 24, 6),
    figure("D5", 40, 8),
    figure("D6", 60, 10),
    figure("D7", 84, 12),
    figure("D8", 112, 14),
    figure("E6", 72, 12),
    figure("E7", 126, 18),
    E8,
];

/// More lines than this turn to mud at thumbnail size.
const MOST_POINTS_IN_A_THUMBNAIL: usize = 60;

/// The figure for a post or project, and the point to mark on it. The same name
/// always gets the same ones.
fn for_name(name: &str) -> (Figure, usize) {
    let hash = name.bytes().fold(7usize, |hash, byte| {
        hash.wrapping_mul(31) % 65_521 + usize::from(byte)
    });
    let mut clear = ALL
        .iter()
        .filter(|f| f.points <= MOST_POINTS_IN_A_THUMBNAIL);
    let count = clear.clone().count();
    let figure = *clear.nth(hash % count).unwrap_or(&E8);
    (figure, hash / count % figure.steps)
}

fn drawing<F: Fn() -> f64 + Send + 'static>(file: &str, mark: F) -> impl IntoView + use<F> {
    let file = format!("/public/figures/{file}.svg");
    view! {
        <svg class="figure" viewBox="-103 -103 206 206" aria-hidden="true">
            <use href=format!("{file}#figure")/>
            <use
                class="mark"
                href=format!("{file}#mark")
                style=move || format!("transform:rotate({}deg)", mark())
            />
        </svg>
    }
}

/// Renders a figure with its marked point turned by some number of steps.
fn turned(figure: Figure, step: impl Fn() -> usize + Send + 'static) -> impl IntoView {
    drawing(&figure.name.to_lowercase(), move || {
        360.0 * step() as f64 / figure.steps as f64
    })
}

/// The framed figure that stands for a post or project.
pub fn plate(name: &str) -> impl IntoView + use<> {
    let (figure, step) = for_name(name);
    span().class("plate").child(turned(figure, move || step))
}

/// A figure with a wedge missing, for pages that are missing too.
pub fn incomplete() -> impl IntoView {
    drawing("missing", || 0.0)
}

/// E8, with a button that applies its Coxeter element.
pub fn turntable() -> impl IntoView {
    let step = RwSignal::new(0_usize);
    div().class("turntable").child((
        turned(E8, move || step.get()),
        div().class("turntable-controls").child((
            button()
                .class("key")
                .attr("type", "button")
                .on(ev::click, move |_| step.update(|step| *step += 1))
                .child("Turn it one step"),
            p().attr("role", "status")
                .child(move || format!("Step {} of {}", step.get() % E8.steps, E8.steps)),
        )),
        p().class("soft").child(
            "This is E8, 240 points in eight dimensions. It looks the same after every turn. \
             Only the marked point gives it away.",
        ),
    ))
}

/// A figure in the catalog. Pressing it turns it.
pub fn tile(figure: Figure) -> impl IntoView {
    let step = RwSignal::new(0_usize);
    button()
        .class("tile")
        .attr("type", "button")
        .attr("aria-label", format!("Turn {} one step", figure.name))
        .on(ev::click, move |_| step.update(|step| *step += 1))
        .child((
            span()
                .class("plate")
                .child(turned(figure, move || step.get())),
            strong().child(figure.name),
            small().child(format!("{} points", figure.points)),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn names_keep_their_figure_and_use_every_clear_one() {
        assert_eq!(for_name("a-post"), for_name("a-post"));
        let used: BTreeSet<_> = (1..=200)
            .map(|n| for_name(&format!("notes-on-topic-{n}")).0.name)
            .collect();
        assert_eq!(used.len(), 8, "{used:?}");
    }

    #[test]
    fn the_mark_stays_within_one_turn() {
        for n in 1..=200 {
            let (figure, step) = for_name(&format!("post-{n}"));
            assert!(step < figure.steps);
        }
    }
}
