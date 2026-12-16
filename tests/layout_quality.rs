//! Definition tests for the layout-quality metrics in `common::quality`.
//!
//! Each test checks one definition on hand-built points or on a tiny inline source, so the
//! metric code cannot silently drift from the documented meaning.
mod common;
use common::crossings::{edge_routes, polyline_routes};
use common::labels::{ADJACENCY_LIMIT, LabelKind, example_labels, label_report};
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

/// Prints the label adjacency and clarity baseline of every example (see
/// `docs/layout-quality.md`, "Label adjacency baseline"). Measurement only: no assertion beyond
/// finite values.
#[test]
fn label_adjacency_report() {
    println!(
        "{:<22} {:>6} {:>5} {:>8} {:>8} {:>5} {:>8} {:>6} {:>5} {:>7}  worst (text adj clarity)",
        "input", "labels", "endp", "mean", "max", ">24", "clarity", "titles", "ties", "contain"
    );
    for name in example_names() {
        let s = example_labels(&name);
        assert!(
            s.mean_adjacency.is_finite() && s.max_adjacency.is_finite(),
            "{name}"
        );
        let worst: Vec<String> = s
            .worst
            .iter()
            .map(|l| format!("{:?} ({:.1} {})", l.text, l.adjacency, l.clarity))
            .collect();
        println!(
            "{:<22} {:>6} {:>5} {:>8.1} {:>8.1} {:>5} {:>8} {:>6} {:>5} {:>7}  {}",
            name,
            s.labels,
            s.endpoint_labels,
            s.mean_adjacency,
            s.max_adjacency,
            s.over_limit,
            s.clarity_violations,
            s.titles,
            s.ties,
            s.containers,
            worst.join("; ")
        );
    }
}

/// Hand-built primitives: a label beside its route, a far label, and a label crossed by a second
/// route. Ownership is by nearest centre, so the crossing route must have its centre farther away.
#[test]
fn label_adjacency_sanity() {
    let text = |x: f64, y: f64, s: &str| Primitive::Text {
        position: p(x, y),
        text: s.to_string(),
        style: TextStyle::default(),
        metrics: TextMetrics {
            width: 30.0,
            ascent: 10.0,
            descent: 4.0,
        },
    };
    let route = |points: Vec<Point>| Primitive::Polyline {
        points,
        dashed: false,
    };
    // Label bounds: x 40..70, y 30..44 (centre 55, 37).
    let straight = |y: f64| route(vec![p(0.0, y), p(200.0, y), p(400.0, y)]);

    // Title first, then a label 6 units above its route.
    let near = label_report(&[
        text(0.0, 14.0, "Title"),
        straight(50.0),
        text(40.0, 40.0, "near"),
    ]);
    assert_eq!(near.titles, 1);
    assert_eq!(near.labels.len(), 1);
    assert_eq!(near.labels[0].kind, LabelKind::Edge);
    assert!((near.labels[0].adjacency - 6.0).abs() < 1e-6, "{near:?}");
    assert_eq!(near.labels[0].clarity, 0);

    // Same route, label 240 units away from it.
    let far = label_report(&[straight(50.0), text(40.0, 300.0, "far")]);
    assert!(far.labels[0].adjacency > ADJACENCY_LIMIT, "{far:?}");
    assert!((far.labels[0].adjacency - 240.0).abs() < 1e-6);

    // Owner route A runs 2 units below the label; route B crosses the label's left part and is
    // farther from the centre, so it is a clarity violation of the label owned by A.
    let crossed = label_report(&[
        straight(46.0),
        route(vec![p(41.0, 0.0), p(41.0, 15.0), p(41.0, 31.0)]),
        text(40.0, 40.0, "crossed"),
    ]);
    assert_eq!(crossed.labels.len(), 1);
    assert!(
        (crossed.labels[0].adjacency - 2.0).abs() < 1e-6,
        "{crossed:?}"
    );
    assert_eq!(crossed.labels[0].clarity, 1);
}

/// A two-line label ("Reads/writes" over "[SQL]", centred on one axis, baselines one line pitch
/// apart) is one label: one rectangle, one owner, one adjacency value.
#[test]
fn multi_line_label_is_one_label() {
    let text = |x: f64, y: f64, s: &str, width: f64| Primitive::Text {
        position: p(x, y),
        text: s.to_string(),
        style: TextStyle::default(),
        metrics: TextMetrics {
            width,
            ascent: 10.0,
            descent: 4.0,
        },
    };
    // Line 1 bounds x 40..70, y 30..44; line 2 centred on x 55 (width 20), y 48..62.
    let prims = [
        Primitive::Polyline {
            points: vec![p(0.0, 70.0), p(200.0, 70.0), p(400.0, 70.0)],
            dashed: false,
        },
        text(40.0, 40.0, "Reads/writes", 30.0),
        text(45.0, 58.0, "[SQL]", 20.0),
    ];
    let report = label_report(&prims);
    assert_eq!(report.labels.len(), 1, "{report:?}");
    assert_eq!(report.labels[0].text, "Reads/writes [SQL]");
    // Union rectangle y 30..62 is 8 units above the route at y 70.
    assert!(
        (report.labels[0].adjacency - 8.0).abs() < 1e-6,
        "{report:?}"
    );
}

/// A two-point route whose open chevron arrowhead follows as a polyline is an edge route.
#[test]
fn two_point_chevron_edge_is_a_route() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(0.0, 50.0), p(100.0, 50.0)],
            dashed: false,
        },
        Primitive::Polyline {
            points: vec![p(90.0, 45.0), p(100.0, 50.0), p(90.0, 55.0)],
            dashed: false,
        },
    ];
    let routes = polyline_routes(&prims);
    assert_eq!(routes.len(), 1, "{routes:?}");
    assert_eq!(routes[0], vec![p(0.0, 50.0), p(100.0, 50.0)]);
}
