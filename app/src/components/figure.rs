//! Root system figures, the site's one piece of ornament.
//!
//! A Coxeter element is the product of every mirror in a kaleidoscope. Applied
//! to a root system drawn on its Coxeter plane it turns the picture by one
//! step, so a single wedge, repeated, gives the whole figure. That is how it is
//! drawn here: one wedge is computed, and SVG `<use>` elements rotate it.

use leptos::{html::div, prelude::*};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::LazyLock;

/// A root, as whole-number multiples of the simple roots.
type Root = Vec<i32>;

/// A Dynkin diagram: a chain of `rank - 1` nodes with one more node attached
/// at `branch`. Branch 1 gives the D series and branch 2 the E series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagram {
    rank: usize,
    branch: usize,
}

/// 240 roots and 30-fold symmetry.
pub const E8: Diagram = Diagram { rank: 8, branch: 2 };
/// 126 roots and 18-fold symmetry.
pub const E7: Diagram = Diagram { rank: 7, branch: 2 };
/// 72 roots and 12-fold symmetry.
pub const E6: Diagram = Diagram { rank: 6, branch: 2 };

const POST_DIAGRAMS: [Diagram; 6] = [
    Diagram { rank: 5, branch: 1 },
    Diagram { rank: 6, branch: 1 },
    Diagram { rank: 7, branch: 1 },
    Diagram { rank: 8, branch: 1 },
    E6,
    E7,
];

/// The diagram for a post. The same slug always gets the same one.
#[must_use]
pub fn for_slug(slug: &str) -> Diagram {
    let hash = slug.bytes().fold(7usize, |hash, byte| {
        hash.wrapping_mul(31) % 65_521 + usize::from(byte)
    });
    POST_DIAGRAMS[hash % POST_DIAGRAMS.len()]
}

/// One wedge of a figure with radius 100, centered on the origin.
struct Wedge {
    /// How many copies complete the figure: the Coxeter number.
    copies: usize,
    lines: Vec<[(f64, f64); 2]>,
    points: Vec<(f64, f64)>,
}

impl Diagram {
    fn joined(self, a: usize, b: usize) -> bool {
        let (low, high) = (a.min(b), a.max(b));
        if high == self.rank - 1 {
            low == self.branch
        } else {
            high - low == 1
        }
    }

    /// Splits the nodes into two sets with no joins inside either.
    fn is_even(self, node: usize) -> bool {
        if node == self.rank - 1 {
            self.branch % 2 == 1
        } else {
            node.is_multiple_of(2)
        }
    }

    /// Inner product of two roots, which all have squared length 2.
    fn inner(self, a: &[i32], b: &[i32]) -> i32 {
        (0..self.rank).map(|i| a[i] * self.with_simple(b, i)).sum()
    }

    /// Inner product of `root` with simple root `i`.
    fn with_simple(self, root: &[i32], i: usize) -> i32 {
        let neighbors: i32 = (0..self.rank)
            .filter(|&j| j != i && self.joined(i, j))
            .map(|j| root[j])
            .sum();
        2 * root[i] - neighbors
    }

    fn reflect(self, root: &[i32], mirror: usize) -> Root {
        let mut image = root.to_vec();
        image[mirror] -= self.with_simple(root, mirror);
        image
    }

    /// Every root: the simple ones and all their reflections.
    fn roots(self) -> Vec<Root> {
        let mut found = BTreeSet::new();
        let mut queue: Vec<Root> = (0..self.rank)
            .map(|i| (0..self.rank).map(|j| i32::from(i == j)).collect())
            .collect();
        while let Some(root) = queue.pop() {
            if found.insert(root.clone()) {
                queue.extend((0..self.rank).map(|mirror| self.reflect(&root, mirror)));
            }
        }
        found.into_iter().collect()
    }

    /// The Coxeter element: one reflection in every mirror.
    fn turn(self, root: &[i32]) -> Root {
        let mirrors = (0..self.rank).filter(|&i| self.is_even(i));
        mirrors
            .chain((0..self.rank).filter(|&i| !self.is_even(i)))
            .fold(root.to_vec(), |root, mirror| self.reflect(&root, mirror))
    }

    /// Positions of the roots on the Coxeter plane.
    fn project(self, roots: &[Root], copies: usize) -> Vec<(f64, f64)> {
        // Leading eigenvector of the diagram, by repeated multiplication.
        let mut weights = vec![1.0_f64; self.rank];
        for _ in 0..200 {
            let next: Vec<f64> = (0..self.rank)
                .map(|i| {
                    let neighbors: f64 = (0..self.rank)
                        .filter(|&j| j != i && self.joined(i, j))
                        .map(|j| weights[j])
                        .sum();
                    weights[i] + neighbors
                })
                .collect();
            let largest = next.iter().copied().fold(0.0, f64::max);
            weights = next.into_iter().map(|w| w / largest).collect();
        }

        // The two node sets give two directions, half a step apart.
        let (sin, cos) = (std::f64::consts::PI / copies as f64).sin_cos();
        let mut positions: Vec<(f64, f64)> = roots
            .iter()
            .map(|root| {
                let along = |even: bool| -> f64 {
                    (0..self.rank)
                        .filter(|&i| self.is_even(i) == even)
                        .map(|i| f64::from(root[i]) * weights[i])
                        .sum()
                };
                let (a, b) = (along(true), along(false));
                (a, (b - a * cos) / sin)
            })
            .collect();
        let radius = positions
            .iter()
            .map(|(x, y)| x.hypot(*y))
            .fold(0.0, f64::max);
        for (x, y) in &mut positions {
            *x *= 100.0 / radius;
            *y *= 100.0 / radius;
        }
        positions
    }

    fn wedge(self) -> Wedge {
        let roots = self.roots();
        let copies = roots.len() / self.rank;
        let positions = self.project(&roots, copies);
        let index: HashMap<&Root, usize> = roots.iter().zip(0..).collect();
        let turned: Vec<usize> = roots.iter().map(|root| index[&self.turn(root)]).collect();

        let step = std::f64::consts::TAU / copies as f64;
        // Of the copies of an item, keep the one that lies in the first wedge.
        let distance = |(x, y): (f64, f64)| {
            let angle = y.atan2(x).rem_euclid(std::f64::consts::TAU);
            (angle - step / 2.0).abs()
        };

        let mut points = Vec::new();
        let mut seen = vec![false; roots.len()];
        for start in 0..roots.len() {
            let orbit: Vec<usize> = std::iter::successors(Some(start), |&i| Some(turned[i]))
                .take(copies)
                .collect();
            if !seen[start] {
                orbit.iter().for_each(|&i| seen[i] = true);
                points.extend(
                    orbit
                        .into_iter()
                        .map(|i| positions[i])
                        .min_by(|a, b| distance(*a).total_cmp(&distance(*b))),
                );
            }
        }

        let mut lines = Vec::new();
        let mut seen = BTreeSet::new();
        for a in 0..roots.len() {
            for b in a + 1..roots.len() {
                if self.inner(&roots[a], &roots[b]) != 1 || seen.contains(&(a, b)) {
                    continue;
                }
                let orbit: Vec<(usize, usize)> =
                    std::iter::successors(Some((a, b)), |&(a, b)| Some((turned[a], turned[b])))
                        .take(copies)
                        .collect();
                seen.extend(orbit.iter().map(|&(a, b)| (a.min(b), a.max(b))));
                lines.extend(
                    orbit
                        .into_iter()
                        .map(|(a, b)| [positions[a], positions[b]])
                        .min_by(|p, q| {
                            let middle = |[a, b]: &[(f64, f64); 2]| (a.0 + b.0, a.1 + b.1);
                            distance(middle(p)).total_cmp(&distance(middle(q)))
                        }),
                );
            }
        }
        Wedge {
            copies,
            lines,
            points,
        }
    }

    /// The figure as SVG, with the last `missing` wedges left out.
    fn svg(self, missing: usize) -> String {
        let wedge = self.wedge();
        let mut path = String::new();
        for [(x1, y1), (x2, y2)] in &wedge.lines {
            let _ = write!(path, "M{x1:.1} {y1:.1}L{x2:.1} {y2:.1}");
        }
        let mut dots = String::new();
        for (x, y) in &wedge.points {
            let _ = write!(dots, r#"<circle cx="{x:.1}" cy="{y:.1}" r="1"/>"#);
        }
        let mut svg = format!(
            r#"<svg viewBox="-102 -102 204 204" aria-hidden="true"><defs><path id="lines" d="{path}"/><g id="points">{dots}</g></defs>"#
        );
        // All the lines first, so that none cross over the points.
        for part in ["lines", "points"] {
            for copy in 0..wedge.copies.saturating_sub(missing) {
                let degrees = 360.0 * copy as f64 / wedge.copies as f64;
                let _ = write!(
                    svg,
                    r##"<use href="#{part}" transform="rotate({degrees:.3})"/>"##
                );
            }
        }
        svg.push_str("</svg>");
        svg
    }
}

/// The E8 figure for the home page. It is by far the slowest to compute, so it
/// is kept.
pub fn home() -> impl IntoView {
    static SVG: LazyLock<String> = LazyLock::new(|| E8.svg(0));
    div().class("figure").inner_html(SVG.as_str())
}

/// Renders a figure. Use one per page: its wedge has fixed element ids.
pub fn component(diagram: Diagram) -> impl IntoView {
    div().class("figure").inner_html(diagram.svg(0))
}

/// A figure with a wedge missing, for pages that are missing too.
pub fn incomplete(diagram: Diagram) -> impl IntoView {
    div().class("figure").inner_html(diagram.svg(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_systems_have_their_known_sizes() {
        for (diagram, roots, copies, neighbors) in [
            (Diagram { rank: 5, branch: 1 }, 40, 8, 12),
            (Diagram { rank: 8, branch: 1 }, 112, 14, 24),
            (E6, 72, 12, 20),
            (E7, 126, 18, 32),
            (E8, 240, 30, 56),
        ] {
            let wedge = diagram.wedge();
            assert_eq!(diagram.roots().len(), roots, "{diagram:?}");
            assert_eq!(wedge.copies, copies, "{diagram:?}");
            assert_eq!(wedge.points.len(), diagram.rank, "{diagram:?}");
            assert_eq!(
                wedge.lines.len() * copies,
                roots * neighbors / 2,
                "{diagram:?}"
            );
        }
    }

    /// Without this, rotated copies of the wedge would not join up.
    #[test]
    fn the_coxeter_element_turns_the_figure_by_one_step() {
        for diagram in POST_DIAGRAMS.into_iter().chain([E8]) {
            let roots = diagram.roots();
            let copies = roots.len() / diagram.rank;
            let positions = diagram.project(&roots, copies);
            let step = std::f64::consts::TAU / copies as f64;
            let turned: Vec<usize> = roots
                .iter()
                .map(|root| {
                    let image = diagram.turn(root);
                    roots.iter().position(|root| *root == image).unwrap()
                })
                .collect();
            let turns_by = |angle: f64| {
                let (sin, cos) = angle.sin_cos();
                positions.iter().zip(&turned).all(|((x, y), &image)| {
                    let (to_x, to_y) = positions[image];
                    (x * cos - y * sin - to_x).abs() < 1e-6
                        && (x * sin + y * cos - to_y).abs() < 1e-6
                })
            };
            assert!(turns_by(step) || turns_by(-step), "{diagram:?}");
        }
    }

    #[test]
    fn svg_repeats_one_wedge() {
        let count = |svg: &str| svg.matches("<use").count();
        assert_eq!(count(&E8.svg(0)), 2 * 30);
        assert_eq!(count(&E8.svg(1)), 2 * 29);
        assert!(E8.svg(0).len() < 15_000, "{}", E8.svg(0).len());
    }

    #[test]
    fn posts_keep_their_figure_and_use_every_kind() {
        assert_eq!(for_slug("a-post"), for_slug("a-post"));
        let used = (1..=60)
            .map(|n| for_slug(&format!("notes-on-topic-{n}")))
            .map(|diagram| (diagram.rank, diagram.branch))
            .collect::<BTreeSet<_>>();
        assert_eq!(used.len(), POST_DIAGRAMS.len(), "{used:?}");
    }
}
