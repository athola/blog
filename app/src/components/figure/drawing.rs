//! Computes the files in `public/figures/`. Only the tests use this: they check
//! the files against it, and `UPDATE_FIGURES=1` writes them.
//!
//! A Coxeter element is the product of every mirror in a kaleidoscope. Applied
//! to a root system drawn on its Coxeter plane it turns the picture by one
//! step, so a single wedge, repeated, gives the whole figure. That is how it is
//! drawn here: one wedge is computed, and SVG `<use>` elements rotate it.

use super::{ALL, Figure};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// A root, as whole-number multiples of the simple roots.
type Root = Vec<i32>;

/// A Dynkin diagram: a chain of `rank - 1` nodes with one more node attached
/// at `branch`. Branch 0 gives the A series, 1 the D series and 2 the E series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Diagram {
    rank: usize,
    branch: usize,
}

/// One wedge of a figure with radius 100, centered on the origin.
struct Wedge {
    /// How many copies complete the figure: the Coxeter number.
    copies: usize,
    lines: Vec<[(f64, f64); 2]>,
    points: Vec<(f64, f64)>,
    /// The marked point, then the points it is joined to.
    star: Vec<(f64, f64)>,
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
        // Rounding settles ties the same way on every machine.
        let distance = |(x, y): (f64, f64)| {
            let angle = (y.atan2(x) + 1e-9).rem_euclid(std::f64::consts::TAU);
            ((angle - step / 2.0).abs() * 1e6).round() + angle * 1e-3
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
            star: self.star(&roots, &positions),
        }
    }

    /// The highest of the outermost points, then every point it is joined to.
    fn star(self, roots: &[Root], positions: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let rank = |&i: &usize| {
            let (x, y) = positions[i];
            let outermost = (x.hypot(y) * 1e6).round();
            (outermost, (-y * 1e6).round(), (x * 1e6).round())
        };
        let center = (0..roots.len())
            .max_by(|a, b| rank(a).partial_cmp(&rank(b)).unwrap())
            .unwrap();
        let joined = (0..roots.len()).filter(|&i| self.inner(&roots[center], &roots[i]) == 1);
        std::iter::once(center)
            .chain(joined)
            .map(|i| positions[i])
            .collect()
    }

    /// The drawing as a file with two parts for `<use>`: `#figure`, with the
    /// last `missing` wedges left out, and `#mark`, one point and its lines.
    /// Colors are inherited from the page.
    fn svg(self, missing: usize) -> String {
        let wedge = self.wedge();
        let line = |from: (f64, f64), to: (f64, f64)| {
            let [a, b, c, d] = [from.0, from.1, to.0, to.1].map(number);
            format!("M{a} {b}L{c} {d}")
        };
        let lines: String = wedge.lines.iter().map(|&[a, b]| line(a, b)).collect();
        // The more lines, the fainter each one.
        let (width, opacity) = match wedge.lines.len() * wedge.copies {
            0..800 => (1.0, 0.8),
            800..2100 => (0.7, 0.55),
            _ => (0.4, 0.4),
        };
        let radius = if self.rank > 7 { 1.0 } else { 1.6 };
        let mut points = String::new();
        for &(x, y) in &wedge.points {
            let (x, y) = (number(x), number(y));
            let _ = write!(points, r#"<circle cx="{x}" cy="{y}" r="{radius}"/>"#);
        }
        // All the lines first, so that none cross over the points.
        let mut figure = String::new();
        for part in ["lines", "points"] {
            for copy in 0..wedge.copies - missing {
                let degrees = 360.0 * copy as f64 / wedge.copies as f64;
                let _ = write!(
                    figure,
                    r##"<use href="#{part}" transform="rotate({degrees:.3})"/>"##
                );
            }
        }
        let center = wedge.star[0];
        let fan: String = wedge.star[1..].iter().map(|&to| line(center, to)).collect();
        let (x, y) = (number(center.0), number(center.1));
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-103 -103 206 206"><defs><path id="lines" fill="none" stroke-width="{width}" stroke-opacity="{opacity}" vector-effect="non-scaling-stroke" d="{lines}"/><g id="points" stroke="none">{points}</g></defs><g id="figure">{figure}</g><g id="mark"><path fill="none" stroke-width="1.6" vector-effect="non-scaling-stroke" d="{fan}"/><circle stroke="none" cx="{x}" cy="{y}" r="4.5"/></g></svg>
"##
        )
    }
}

/// One decimal, without a sign on zero.
fn number(value: f64) -> String {
    let text = format!("{value:.1}");
    if text == "-0.0" { "0.0".into() } else { text }
}

fn diagram(figure: Figure) -> Diagram {
    let (series, rank) = figure.name.split_at(1);
    Diagram {
        rank: rank.parse().unwrap(),
        branch: ["A", "D", "E"].iter().position(|s| *s == series).unwrap(),
    }
}

#[test]
fn root_systems_have_their_known_sizes() {
    for (name, neighbors) in [
        ("A5", 8),
        ("D5", 12),
        ("D8", 24),
        ("E6", 20),
        ("E7", 32),
        ("E8", 56),
    ] {
        let figure = ALL.into_iter().find(|f| f.name == name).unwrap();
        let wedge = diagram(figure).wedge();
        assert_eq!(wedge.star.len(), neighbors + 1, "{name}");
        assert_eq!(
            wedge.lines.len() * wedge.copies,
            figure.points * neighbors / 2,
            "{name}"
        );
    }
    for figure in ALL {
        let diagram = diagram(figure);
        assert_eq!(diagram.roots().len(), figure.points, "{figure:?}");
        assert_eq!(diagram.wedge().copies, figure.steps, "{figure:?}");
        assert_eq!(diagram.wedge().points.len(), diagram.rank, "{figure:?}");
    }
}

/// Without this, rotated copies of the wedge would not join up.
#[test]
fn the_coxeter_element_turns_the_figure_by_one_step() {
    for figure in ALL {
        let diagram = diagram(figure);
        let roots = diagram.roots();
        let positions = diagram.project(&roots, figure.steps);
        let index: HashMap<&Root, usize> = roots.iter().zip(0..).collect();
        let step = std::f64::consts::TAU / figure.steps as f64;
        let turns_by = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            positions.iter().zip(&roots).all(|((x, y), root)| {
                let (to_x, to_y) = positions[index[&diagram.turn(root)]];
                (x * cos - y * sin - to_x).abs() < 1e-6 && (x * sin + y * cos - to_y).abs() < 1e-6
            })
        };
        assert!(turns_by(step) || turns_by(-step), "{figure:?}");
    }
}

#[test]
fn the_files_are_up_to_date() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../public/figures");
    let whole = ALL.map(|figure| (figure.name.to_lowercase(), diagram(figure).svg(0)));
    let e6 = Diagram { rank: 6, branch: 2 };
    let broken = ("missing".to_string(), e6.svg(1));
    for (name, svg) in whole.into_iter().chain([broken]) {
        let path = format!("{folder}/{name}.svg");
        if std::env::var_os("UPDATE_FIGURES").is_some() {
            std::fs::write(&path, &svg).unwrap();
        }
        assert!(svg.len() < 12_000, "{path} is {} bytes", svg.len());
        let file = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            file == svg,
            "{path} is out of date: run with UPDATE_FIGURES=1"
        );
    }
}
