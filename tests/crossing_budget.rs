//! Ratchet for edge crossings in `examples/diagrams`, measured with `common::crossings`.
//!
//! Each recorded value is the scene-geometry count at the time the ratchet was introduced.
//! A measured count may fall below its recorded value; any increase fails the test. Lower the
//! recorded value when an example improves. Examples recorded at zero must stay at zero.
mod common;
use common::crossings::{example_crossings, example_overlap};

/// Examples with edge crossings at the time of measurement (scene geometry, not SVG text).
const CROSSING_BASELINE: &[(&str, usize)] = &[
    ("c4-container", 6),
    ("endpoint-labels", 8),
    ("c4-component", 3),
    ("components", 1),
    ("usecase-boundary", 4),
];

/// Examples measured with no edge crossings.
const ZERO_BASELINE: &[&str] = &[
    "activity",
    "activity-fork",
    "activity-notes",
    "activity-repeat",
    "activity-swimlanes",
    "c4-context",
    "class-packages",
    "class-routing",
    "classes",
    "classes-extended",
    "cyclic-classes",
    "component-packages",
    "mindmap",
    "objects",
    "sequence",
    "sequence-extended",
    "sequence-dark",
    "sequence-notes",
    "sequence-numbering",
    "sequence-order",
    "sequence-parallel",
    "sequence-groups",
    "sequence-spacers",
    "state",
    "usecases",
];

#[test]
fn examples_with_crossings_do_not_regress() {
    for &(name, baseline) in CROSSING_BASELINE {
        let measured = example_crossings(name);
        assert!(
            measured <= baseline,
            "{name}: {measured} crossings exceeds baseline {baseline}"
        );
    }
}

#[test]
fn zero_crossing_examples_stay_at_zero() {
    for &name in ZERO_BASELINE {
        assert_eq!(example_crossings(name), 0, "{name} gained crossings");
    }
}

/// Examples whose routes share collinear stretches, with the measured total overlap length.
/// The activity fork bars gather flows onto shared stubs; that family is not graph-routed.
///
/// `c4-container` (53.64, was 63.64 before the graph gap change) was not measured before the
/// open-chevron routes were counted (see `docs/layout-quality.md`, "Label adjacency baseline
/// (corrected)"). It is recorded, not fixed.
const OVERLAP_BASELINE: &[(&str, f64)] = &[("activity-fork", 16.35), ("c4-container", 53.64)];

#[test]
fn examples_do_not_draw_edges_on_top_of_each_other() {
    for name in CROSSING_BASELINE
        .iter()
        .map(|(n, _)| *n)
        .chain(ZERO_BASELINE.iter().copied())
    {
        let allowed = OVERLAP_BASELINE
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0.0, |(_, v)| *v);
        let measured = example_overlap(name);
        assert!(
            measured <= allowed + 0.01,
            "{name}: collinear overlap {measured} exceeds {allowed}"
        );
    }
}

#[test]
fn every_example_is_covered_by_a_ratchet_entry() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/diagrams");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "puml"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let mut covered: Vec<String> = CROSSING_BASELINE
        .iter()
        .map(|(n, _)| n.to_string())
        .chain(ZERO_BASELINE.iter().map(|n| n.to_string()))
        .collect();
    covered.sort();
    assert_eq!(names, covered);
}
