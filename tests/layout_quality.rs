//! Definition tests for the layout-quality metrics in `common::quality`.
//!
//! Each test checks one definition on hand-built points or on a tiny inline source, so the
//! metric code cannot silently drift from the documented meaning.
mod common;
use common::crossings::edge_routes;
use common::quality::{
    count_bends, example_quality, fixture_quality, route_bends, route_length, scene_aspect,
    scene_surface, total_length,
};
use plantuml_rs::*;
use std::path::{Path, PathBuf};

/// Sorted `.puml` stems of `examples/diagrams`.
fn example_names() -> Vec<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/diagrams");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "puml"))
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
        .collect();
    names.sort();
    names
}

/// Every `.puml` under `tests/reference`, as repository-relative paths in sorted order.
/// The directory walk is iterative (explicit stack).
fn reference_fixtures() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.join("tests/reference")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "puml") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
        .iter()
        .map(|p| p.strip_prefix(root).unwrap().to_str().unwrap().to_string())
        .collect()
}

/// Bends of every example at the time of measurement (sorted by name, scene geometry). Bends
/// may fall below the recorded value; lower the value only for examples that improve.
const BEND_BASELINE: &[(&str, usize)] = &[
    ("activity", 16),
    ("activity-fork", 16),
    ("activity-notes", 16),
    ("activity-repeat", 12),
    ("activity-swimlanes", 4),
    ("c4-component", 65),
    ("c4-container", 49),
    ("c4-context", 14),
    ("class-packages", 6),
    ("class-routing", 29),
    ("classes", 4),
    ("classes-extended", 0),
    ("component-packages", 6),
    ("components", 17),
    ("cyclic-classes", 19),
    ("endpoint-labels", 11),
    ("mindmap", 12),
    ("objects", 11),
    ("sequence", 1),
    ("sequence-extended", 3),
    ("sequence-notes", 0),
    ("state", 15),
    ("usecase-boundary", 10),
    ("usecases", 27),
];

#[test]
fn examples_do_not_gain_bends() {
    for &(name, baseline) in BEND_BASELINE {
        let measured = example_quality(name).bends;
        assert!(
            measured <= baseline,
            "{name}: {measured} bends exceeds baseline {baseline}"
        );
    }
}

#[test]
fn every_example_has_a_bend_baseline() {
    let recorded: Vec<String> = BEND_BASELINE.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(recorded, example_names());
}

/// Prints one row per example and reference fixture. Only checks that every example renders
/// and that its values are finite.
#[test]
fn quality_report() {
    println!(
        "{:<48} {:>9} {:>10} {:>6} {:>10} {:>7} {:>10} {:>6}",
        "input", "crossings", "overlap", "bends", "surface", "aspect", "length", "scenes"
    );
    for name in example_names() {
        let q = example_quality(&name);
        assert!(q.overlap.is_finite() && q.surface.is_finite(), "{name}");
        assert!(q.aspect.is_finite() && q.length.is_finite(), "{name}");
        println!(
            "{:<48} {:>9} {:>10.2} {:>6} {:>10.0} {:>7.3} {:>10.1} {:>6}",
            name, q.crossings, q.overlap, q.bends, q.surface, q.aspect, q.length, q.scenes
        );
    }
    for path in reference_fixtures() {
        match fixture_quality(&path) {
            Some(q) => println!(
                "{:<48} {:>9} {:>10.2} {:>6} {:>10.0} {:>7.3} {:>10.1} {:>6}",
                path, q.crossings, q.overlap, q.bends, q.surface, q.aspect, q.length, q.scenes
            ),
            None => println!("{path:<28} error"),
        }
    }
}

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn with_inline<T>(name: &str, source: &str, metric: impl Fn(&[Scene]) -> T) -> T {
    let pipeline = Pipeline::new(
        vec![SourceDocument::new(name, source.to_string())],
        Options::default(),
    )
    .unwrap()
    .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    metric(pipeline.scenes())
}

#[test]
fn straight_route_has_no_bends() {
    assert_eq!(route_bends(&[p(0.0, 0.0), p(10.0, 0.0)]), 0);
    assert_eq!(
        route_bends(&[p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0)]),
        0,
        "collinear interior point is not a bend"
    );
}

#[test]
fn l_and_z_routes_count_each_corner() {
    let l = [p(0.0, 0.0), p(0.0, 10.0), p(20.0, 10.0)];
    assert_eq!(route_bends(&l), 1, "L route has one corner");
    let z = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(20.0, 10.0)];
    assert_eq!(route_bends(&z), 2, "Z route has two corners");
}

#[test]
fn zero_length_segments_add_no_bends() {
    let l = [
        p(0.0, 0.0),
        p(0.0, 0.0),
        p(0.0, 10.0),
        p(0.0, 10.0),
        p(20.0, 10.0),
    ];
    assert_eq!(route_bends(&l), 1, "repeated points must not add corners");
}

#[test]
fn reversal_counts_two_bends() {
    let u = [p(0.0, 0.0), p(0.0, 10.0), p(0.0, 5.0)];
    assert_eq!(route_bends(&u), 2, "an exact reversal is two right angles");
}

#[test]
fn self_loop_route_has_three_bends() {
    // exit, column, track, port, side: three interior corners.
    let loop_shape = [
        p(100.0, 30.0),
        p(120.0, 30.0),
        p(120.0, 60.0),
        p(70.0, 60.0),
        p(70.0, 50.0),
    ];
    assert_eq!(route_bends(&loop_shape), 3);

    let (count, bends) = with_inline(
        "self-loop",
        "@startuml\nclass A\nA --> A\n@enduml\n",
        |scenes| {
            let routes: Vec<Vec<Point>> = scenes.iter().flat_map(edge_routes).collect();
            (routes.len(), count_bends(&routes))
        },
    );
    assert_eq!(count, 1, "one self loop should give one route");
    assert_eq!(bends, 3, "self loop must have three bends");
}

#[test]
fn route_length_sums_segments() {
    let l = [p(0.0, 0.0), p(30.0, 0.0), p(30.0, 40.0)];
    assert!((route_length(&l) - 70.0).abs() < 1e-9);
    let with_zero = [p(0.0, 0.0), p(30.0, 0.0), p(30.0, 0.0), p(30.0, 40.0)];
    assert!((route_length(&with_zero) - 70.0).abs() < 1e-9);
    let two = [
        vec![p(0.0, 0.0), p(30.0, 0.0), p(30.0, 40.0)],
        vec![p(0.0, 0.0), p(0.0, 5.0)],
    ];
    assert!((total_length(&two) - 75.0).abs() < 1e-9);
}

#[test]
fn surface_and_aspect_use_scene_canvas() {
    with_inline(
        "two-classes",
        "@startuml\nclass A\nclass B\nA --> B\n@enduml\n",
        check_canvas,
    );
}

fn check_canvas(scenes: &[Scene]) {
    assert!(!scenes.is_empty());
    for scene in scenes {
        let b = scene.bounds();
        let surface = scene_surface(scene);
        let aspect = scene_aspect(scene);
        assert!(
            (surface - b.width * b.height).abs() < 1e-9,
            "surface {surface}"
        );
        assert!(
            (aspect - b.height / b.width).abs() < 1e-9,
            "aspect {aspect}"
        );
        assert!(surface.is_finite() && surface > 0.0, "surface {surface}");
        assert!(aspect.is_finite() && aspect > 0.0, "aspect {aspect}");
    }
}
