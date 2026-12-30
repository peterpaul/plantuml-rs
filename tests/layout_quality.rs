//! Definition tests for the layout-quality metrics in `common::quality`.
//!
//! Each test checks one definition on hand-built points or on a tiny inline source, so the
//! metric code cannot silently drift from the documented meaning.
mod common;
use common::crossings::{edge_routes, example_metric, example_path, polyline_routes};
use common::labels::{
    ADJACENCY_LIMIT, LabelKind, example_labels, label_report, owned_label_report,
    scene_label_report,
};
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

/// Every `.puml` under `tests/reference` except the `dot-engine` subdirectory (dot-engine
/// reference material is not an orthogonal quality fixture), as repository-relative paths in
/// sorted order. The directory walk is iterative (explicit stack).
fn reference_fixtures() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.join("tests/reference")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_none_or(|n| n != "dot-engine") {
                    stack.push(path);
                }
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

/// Clarity violations of every example under the owner rules (labels touched by a route of
/// another edge; measured, see `docs/layout-quality.md`). Lowered only for improved examples.
const CLARITY_BASELINE: &[(&str, usize)] = &[
    ("activity", 0),
    ("activity-fork", 0),
    ("activity-notes", 0),
    ("activity-repeat", 0),
    ("activity-swimlanes", 0),
    ("c4-component", 0),
    ("c4-container", 1),
    ("c4-context", 0),
    ("class-packages", 0),
    ("class-routing", 1),
    ("classes", 0),
    ("classes-extended", 0),
    ("component-packages", 0),
    ("components", 0),
    ("cyclic-classes", 0),
    ("endpoint-labels", 4),
    ("mindmap", 0),
    ("objects", 0),
    ("sequence", 0),
    ("sequence-dark", 0),
    ("sequence-extended", 0),
    ("sequence-groups", 0),
    ("sequence-notes", 0),
    ("sequence-numbering", 0),
    ("sequence-order", 0),
    ("sequence-parallel", 0),
    ("sequence-spacers", 0),
    ("state", 1),
    ("usecase-boundary", 0),
    ("usecases", 0),
];

/// Own-route crossings of every example: segments of a label's own route that enter the label
/// rectangle (`LabelRecord::own_cross`, summed). Not clarity; ratcheted only so that no label
/// gains an own cross. Lowered only when a measured value falls.
const OWN_CROSS_BASELINE: &[(&str, usize)] = &[
    ("activity", 0),
    ("activity-fork", 0),
    ("activity-notes", 0),
    ("activity-repeat", 0),
    ("activity-swimlanes", 0),
    ("c4-component", 0),
    ("c4-container", 1),
    ("c4-context", 0),
    ("class-packages", 0),
    ("class-routing", 1),
    ("classes", 0),
    ("classes-extended", 0),
    ("component-packages", 0),
    ("components", 0),
    ("cyclic-classes", 0),
    ("endpoint-labels", 0),
    ("mindmap", 0),
    ("objects", 0),
    ("sequence", 0),
    ("sequence-dark", 0),
    ("sequence-extended", 0),
    ("sequence-groups", 0),
    ("sequence-notes", 0),
    ("sequence-numbering", 0),
    ("sequence-order", 0),
    ("sequence-parallel", 0),
    ("sequence-spacers", 0),
    ("state", 0),
    ("usecase-boundary", 0),
    ("usecases", 0),
];

/// Bends of every example at the time of measurement (sorted by name, scene geometry). Bends
/// may fall below the recorded value; lower the value only for examples that improve.
const BEND_BASELINE: &[(&str, usize)] = &[
    ("activity", 16),
    ("activity-fork", 12),
    ("activity-notes", 16),
    ("activity-repeat", 12),
    ("activity-swimlanes", 4),
    ("c4-component", 65),
    ("c4-container", 49),
    ("c4-context", 14),
    ("class-packages", 6),
    ("class-routing", 29),
    ("classes", 0),
    ("classes-extended", 0),
    ("component-packages", 6),
    ("components", 17),
    ("cyclic-classes", 19),
    ("endpoint-labels", 11),
    ("mindmap", 12),
    ("objects", 11),
    ("sequence", 1),
    ("sequence-dark", 0),
    ("sequence-extended", 3),
    ("sequence-groups", 0),
    ("sequence-notes", 0),
    ("sequence-numbering", 0),
    ("sequence-order", 0),
    ("sequence-parallel", 0),
    ("sequence-spacers", 2),
    ("state", 15),
    ("usecase-boundary", 10),
    ("usecases", 25),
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

/// Largest horizontal run of a small-offset jog (see `small_offset_jogs`), in scene units. Equal
/// to `FORK_BAR_OVERHANG` in `src/layout/activity.rs`: an offset within a bar's own end margin is
/// a knick, not a branch.
const JOG_LIMIT: f64 = 12.0;

/// Small-offset jogs of one diagram: routes of exactly two bends whose middle run is horizontal
/// with length in `(0, JOG_LIMIT)`. Each returns its middle run as `(start x, end x)`.
fn small_offset_jogs(scenes: &[Scene]) -> Vec<(f64, f64)> {
    let mut jogs = Vec::new();
    for scene in scenes {
        for route in edge_routes(scene) {
            let mut kept: Vec<Point> = Vec::with_capacity(route.len());
            for p in route {
                let same = kept
                    .last()
                    .is_some_and(|q| (q.x - p.x).abs() < 1e-6 && (q.y - p.y).abs() < 1e-6);
                if !same {
                    kept.push(p);
                }
            }
            if kept.len() != 4 || route_bends(&kept) != 2 {
                continue;
            }
            let (b, c) = (kept[1], kept[2]);
            let run = (b.x - c.x).abs();
            if (b.y - c.y).abs() < 1e-6 && run > 1e-6 && run < JOG_LIMIT {
                jogs.push((b.x, c.x));
            }
        }
    }
    jogs
}

/// Small-offset jogs of each activity example that has one. Residual jogs are listed with
/// their reason in `docs/layout-quality.md` ("Activity jogs"); lowered only when a count falls.
const ACTIVITY_JOG_BASELINE: &[(&str, usize)] = &[("activity", 0), ("activity-fork", 2)];

#[test]
fn activity_small_offset_jogs_do_not_grow() {
    for &(name, baseline) in ACTIVITY_JOG_BASELINE {
        let jogs = example_metric(&example_path(name), small_offset_jogs);
        assert!(
            jogs.len() <= baseline,
            "{name}: {} small-offset jogs exceeds baseline {baseline}: {jogs:?}",
            jogs.len()
        );
    }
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
        "{:<22} {:>6} {:>5} {:>8} {:>8} {:>5} {:>8} {:>5} {:>6} {:>7}  worst (text adj clarity)",
        "input", "labels", "endp", "mean", "max", ">24", "clarity", "own", "titles", "contain"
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
            "{:<22} {:>6} {:>5} {:>8.1} {:>8.1} {:>5} {:>8} {:>5} {:>6} {:>7}  {}",
            name,
            s.labels,
            s.endpoint_labels,
            s.mean_adjacency,
            s.max_adjacency,
            s.over_limit,
            s.clarity_violations,
            s.own_cross,
            s.titles,
            s.containers,
            worst.join("; ")
        );
    }
}

/// Hand-built primitives with their owners: a label beside its route, a far label, and a label
/// crossed by a second route. Owners come from the scene, so no nearest-centre guess is used.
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
    // Label bounds: x 40..70, y 30..44.
    let straight = |y: f64| route(vec![p(0.0, y), p(200.0, y), p(400.0, y)]);

    // Title first, then a label 6 units above its route.
    let near = owned_label_report(
        &[
            text(0.0, 14.0, "Title"),
            straight(50.0),
            text(40.0, 40.0, "near"),
        ],
        &[
            Some(Owner::Title),
            Some(Owner::Edge(0)),
            Some(Owner::EdgeLabel(0)),
        ],
    );
    assert_eq!(near.titles, 1);
    assert_eq!(near.labels.len(), 1);
    assert_eq!(near.labels[0].kind, LabelKind::Edge);
    assert!((near.labels[0].adjacency - 6.0).abs() < 1e-6, "{near:?}");
    assert_eq!(near.labels[0].clarity, 0);

    // Same route, label 240 units away from it.
    let far = owned_label_report(
        &[straight(50.0), text(40.0, 300.0, "far")],
        &[Some(Owner::Edge(0)), Some(Owner::EdgeLabel(0))],
    );
    assert!(far.labels[0].adjacency > ADJACENCY_LIMIT, "{far:?}");
    assert!((far.labels[0].adjacency - 240.0).abs() < 1e-6);

    // Owner route A runs 2 units below the label; route B (owned by edge 1) crosses the label's
    // left part, so it is a clarity violation of the label owned by A.
    let crossed = owned_label_report(
        &[
            straight(46.0),
            route(vec![p(41.0, 0.0), p(41.0, 15.0), p(41.0, 31.0)]),
            text(40.0, 40.0, "crossed"),
        ],
        &[
            Some(Owner::Edge(0)),
            Some(Owner::Edge(1)),
            Some(Owner::EdgeLabel(0)),
        ],
    );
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

/// Hand-built owned primitives for the owner rules (see `common::labels`).
fn owned_text(x: f64, y: f64, s: &str, width: f64) -> Primitive {
    Primitive::Text {
        position: p(x, y),
        text: s.to_string(),
        style: TextStyle::default(),
        metrics: TextMetrics {
            width,
            ascent: 10.0,
            descent: 4.0,
        },
    }
}

/// The label is owned by edge 0, whose route is 4 units below it. Edge 1's route touches the
/// label and is closer to the label centre, so the nearest-centre guess would own the label by
/// edge 1 and report adjacency 0 and clarity 0.
#[test]
fn owned_label_uses_its_owner_not_the_nearest_route() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(0.0, 48.0), p(200.0, 48.0), p(400.0, 48.0)],
            dashed: false,
        },
        Primitive::Polyline {
            points: vec![p(55.0, 0.0), p(55.0, 15.0), p(55.0, 31.0)],
            dashed: false,
        },
        owned_text(40.0, 40.0, "owned", 30.0),
    ];
    let owners = [
        Some(Owner::Edge(0)),
        Some(Owner::Edge(1)),
        Some(Owner::EdgeLabel(0)),
    ];
    let report = owned_label_report(&prims, &owners);
    assert_eq!(report.labels.len(), 1, "{report:?}");
    assert_eq!(report.labels[0].kind, LabelKind::Edge);
    assert!(
        (report.labels[0].adjacency - 4.0).abs() < 1e-6,
        "{report:?}"
    );
    assert_eq!(report.labels[0].clarity, 1, "{report:?}");
    assert_eq!(report.unowned, 0);
}

/// The label's own vertical route runs through its rectangle (x 55 is inside 40..70, y 30..44).
/// The route is the label's own, so it is not clarity, but it is an own cross; adjacency is 0.
#[test]
fn owned_label_counts_own_route_through_it() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(55.0, 20.0), p(55.0, 60.0)],
            dashed: false,
        },
        owned_text(40.0, 40.0, "owned", 30.0),
    ];
    let owners = [Some(Owner::Edge(0)), Some(Owner::EdgeLabel(0))];
    let report = owned_label_report(&prims, &owners);
    assert_eq!(report.labels.len(), 1, "{report:?}");
    assert_eq!(report.labels[0].own_cross, 1, "{report:?}");
    assert_eq!(report.labels[0].adjacency, 0.0, "{report:?}");
    assert_eq!(report.labels[0].clarity, 0, "{report:?}");
    assert_eq!(report.own_cross, 1);
}

/// The same vertical running along the label's left border (x 40) touches the rectangle but
/// does not enter its open interior, so it is not an own cross.
#[test]
fn own_route_touching_border_is_not_a_cross() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(40.0, 20.0), p(40.0, 60.0)],
            dashed: false,
        },
        owned_text(40.0, 40.0, "owned", 30.0),
    ];
    let owners = [Some(Owner::Edge(0)), Some(Owner::EdgeLabel(0))];
    let report = owned_label_report(&prims, &owners);
    assert_eq!(report.labels.len(), 1, "{report:?}");
    assert_eq!(report.labels[0].own_cross, 0, "{report:?}");
    assert_eq!(report.own_cross, 0);
}

/// Two lines owned by the same edge label are one label with the union rectangle (as in
/// `multi_line_label_is_one_label`), and the owner, not the grouping rule, decides membership.
#[test]
fn owned_multi_line_label_is_one_label() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(0.0, 70.0), p(200.0, 70.0), p(400.0, 70.0)],
            dashed: false,
        },
        owned_text(40.0, 40.0, "Reads/writes", 30.0),
        owned_text(45.0, 58.0, "[SQL]", 20.0),
    ];
    let owners = [
        Some(Owner::Edge(0)),
        Some(Owner::EdgeLabel(0)),
        Some(Owner::EdgeLabel(0)),
    ];
    let report = owned_label_report(&prims, &owners);
    assert_eq!(report.labels.len(), 1, "{report:?}");
    assert_eq!(report.labels[0].text, "Reads/writes [SQL]");
    assert!(
        (report.labels[0].adjacency - 8.0).abs() < 1e-6,
        "{report:?}"
    );
}

/// Endpoint labels measure to their node (`node: Some`) or to the route terminal at their end
/// (`node: None`).
#[test]
fn owned_endpoint_label_measures_to_its_node() {
    let prims = [
        Primitive::Rect {
            bounds: Bounds {
                x: 0.0,
                y: 100.0,
                width: 100.0,
                height: 40.0,
            },
            fill: String::new(),
            role: "class".to_string(),
        },
        Primitive::Polyline {
            points: vec![p(50.0, 100.0), p(50.0, 50.0), p(200.0, 50.0)],
            dashed: false,
        },
        // Node end: the label starts 10 units right of the node's right side.
        owned_text(110.0, 130.0, "1", 6.0),
        Primitive::Polyline {
            points: vec![p(300.0, 300.0), p(300.0, 200.0)],
            dashed: false,
        },
        // Group end: the label is 10 units right of the route's first point.
        owned_text(310.0, 300.0, "many", 30.0),
    ];
    let owners = [
        Some(Owner::Node(0)),
        Some(Owner::Edge(0)),
        Some(Owner::EndpointLabel {
            edge: 0,
            end: EdgeEnd::Source,
            node: Some(0),
        }),
        Some(Owner::Edge(1)),
        Some(Owner::EndpointLabel {
            edge: 1,
            end: EdgeEnd::Source,
            node: None,
        }),
    ];
    let report = owned_label_report(&prims, &owners);
    assert_eq!(report.labels.len(), 2, "{report:?}");
    assert_eq!(report.labels[0].kind, LabelKind::Endpoint);
    assert!(
        (report.labels[0].adjacency - 10.0).abs() < 1e-6,
        "{report:?}"
    );
    assert_eq!(report.labels[1].kind, LabelKind::Endpoint);
    assert!(
        (report.labels[1].adjacency - 10.0).abs() < 1e-6,
        "{report:?}"
    );
}

/// Text without an owner is counted as unowned and is not a label, whatever its position.
#[test]
fn unowned_text_is_counted_unowned() {
    let prims = [
        Primitive::Polyline {
            points: vec![p(0.0, 50.0), p(200.0, 50.0), p(400.0, 50.0)],
            dashed: false,
        },
        owned_text(40.0, 40.0, "orphan", 30.0),
    ];
    let report = owned_label_report(&prims, &[Some(Owner::Edge(0)), None]);
    assert_eq!(report.unowned, 1, "{report:?}");
    assert!(report.labels.is_empty(), "{report:?}");
}

/// `dispatch` is owned by its own relation. Before the placement pass another route touched the
/// label; S5 moves it beside its own vertical (adjacency 6 to its own route, clarity 0).
#[test]
fn dispatch_true_owner_adjacency() {
    let label = example_scene_labels("class-routing")
        .labels
        .into_iter()
        .find(|l| l.text == "dispatch")
        .expect("dispatch label");
    assert!(label.adjacency > 0.0 && label.adjacency <= 6.0, "{label:?}");
    assert_eq!(label.clarity, 0, "{label:?}");
}

/// Every example has an owner for every text and a label count that matches its owners.
#[test]
fn examples_have_no_unowned_text() {
    for name in example_names() {
        let unowned = example_scene_labels(&name).unowned;
        assert_eq!(unowned, 0, "{name}: text without an owner");
    }
}

/// Clarity is ratcheted: no example may gain a clarity violation (label touched by another route).
#[test]
fn examples_do_not_gain_clarity_violations() {
    for &(name, baseline) in CLARITY_BASELINE {
        let measured = example_labels(name).clarity_violations;
        assert!(
            measured <= baseline,
            "{name}: {measured} clarity violations exceed baseline {baseline}"
        );
    }
}

/// Own-route crossings may not grow in any example (`OWN_CROSS_BASELINE`).
#[test]
fn examples_do_not_gain_own_route_crossings() {
    for &(name, baseline) in OWN_CROSS_BASELINE {
        let measured = example_labels(name).own_cross;
        assert!(
            measured <= baseline,
            "{name}: {measured} own route crossings exceed baseline {baseline}"
        );
    }
}

#[test]
fn every_example_has_an_own_cross_baseline() {
    let recorded: Vec<String> = OWN_CROSS_BASELINE
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert_eq!(recorded, example_names());
}

#[test]
fn every_example_has_a_clarity_baseline() {
    let recorded: Vec<String> = CLARITY_BASELINE
        .iter()
        .map(|(n, _)| n.to_string())
        .collect();
    assert_eq!(recorded, example_names());
}

/// Labels of one example under the owner rules, from its scenes (not the heuristic).
fn example_scene_labels(name: &str) -> common::labels::LabelReport {
    let scenes = common::crossings::example_metric(&common::crossings::example_path(name), |s| {
        s.iter().map(scene_label_report).collect::<Vec<_>>()
    });
    let mut all = common::labels::LabelReport::default();
    for report in scenes {
        all.labels.extend(report.labels);
        all.unowned += report.unowned;
    }
    all
}

/// Parallel-spacing definition (`common::spacing`): distinct routes running parallel at a gap
/// below `MIN_PARALLEL_GAP` with positive projection overlap are a violation.
#[test]
fn parallel_segments_closer_than_the_minimum_gap_violate() {
    let a = vec![p(0.0, 0.0), p(0.0, 10.0)];
    let b = vec![p(1.0, 2.0), p(1.0, 8.0)];
    let report = common::spacing::parallel_spacing(&[a, b]);
    assert_eq!(report.pairs, 1, "one violating pair");
    assert!((report.min_gap.unwrap() - 1.0).abs() < 1e-9);
    // Projection overlap 6, gap 1: 6 * (MIN_PARALLEL_GAP - 1).
    let expected = 6.0 * (common::spacing::MIN_PARALLEL_GAP - 1.0);
    assert!(
        (report.value - expected).abs() < 1e-9,
        "value {}",
        report.value
    );
}

#[test]
fn parallel_segments_at_the_minimum_gap_or_wider_do_not_violate() {
    let a = vec![p(0.0, 0.0), p(0.0, 10.0)];
    let far = vec![p(10.0, 0.0), p(10.0, 10.0)];
    let report = common::spacing::parallel_spacing(&[a.clone(), far]);
    assert_eq!(report.pairs, 0);
    assert_eq!(report.value, 0.0);
    let at_minimum = vec![
        p(common::spacing::MIN_PARALLEL_GAP, 0.0),
        p(common::spacing::MIN_PARALLEL_GAP, 10.0),
    ];
    assert_eq!(common::spacing::parallel_spacing(&[a, at_minimum]).pairs, 0);
}

#[test]
fn crossing_perpendicular_segments_are_not_spacing_violations() {
    let h = vec![p(0.0, 0.0), p(10.0, 0.0)];
    let v = vec![p(5.0, -5.0), p(5.0, 5.0)];
    assert_eq!(common::spacing::parallel_spacing(&[h, v]).pairs, 0);
}

#[test]
fn collinear_touching_at_an_endpoint_is_not_a_spacing_violation() {
    let a = vec![p(0.0, 0.0), p(0.0, 10.0)];
    let b = vec![p(0.0, 10.0), p(0.0, 20.0)];
    let report = common::spacing::parallel_spacing(&[a, b]);
    assert_eq!(report.pairs, 0, "gap 0 belongs to the overlap metric");
    assert_eq!(report.value, 0.0);
}

#[test]
fn violating_pair_from_a_shared_port_is_flagged_separately() {
    // Both routes leave the port (0, 0); route B turns back to a track 3 units below route A.
    let a = vec![p(0.0, 0.0), p(10.0, 0.0)];
    let b = vec![p(0.0, 0.0), p(0.0, 3.0), p(10.0, 3.0)];
    let report = common::spacing::parallel_spacing(&[a, b]);
    assert_eq!(report.pairs, 1);
    assert_eq!(
        report.shared_port_pairs, 1,
        "shared terminal marks the pair"
    );
}

/// Prints the spacing metric per example and reference fixture (`--nocapture`), and the five
/// worst violating pairs across examples and fixtures by value.
#[test]
fn spacing_report() {
    use common::spacing::{SpacingPair, example_spacing, scene_spacing};
    println!(
        "{:<48} {:>8} {:>10} {:>9} {:>8}",
        "input", "pairs", "value", "min gap", "shared"
    );
    let mut worst: Vec<(String, SpacingPair)> = Vec::new();
    let row = |name: &str, r: &common::spacing::SpacingReport| {
        let min = r.min_gap.map_or("-".to_string(), |g| format!("{g:.2}"));
        println!(
            "{:<48} {:>8} {:>10.2} {:>9} {:>8}",
            name, r.pairs, r.value, min, r.shared_port_pairs
        );
    };
    for name in example_names() {
        let r = example_spacing(&name);
        assert!(r.value.is_finite(), "{name}");
        row(&name, &r);
        worst.extend(r.violations.into_iter().map(|v| (name.clone(), v)));
    }
    for path in reference_fixtures() {
        let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(&path);
        match common::crossings::try_metric(&full, scene_spacing) {
            Some(r) => {
                row(&path, &r);
                worst.extend(r.violations.into_iter().map(|v| (path.clone(), v)));
            }
            None => println!("{path:<48} error"),
        }
    }
    worst.sort_by(|a, b| b.1.value.total_cmp(&a.1.value).then(a.0.cmp(&b.0)));
    println!("worst pairs (value, file, scene, routes, segments):");
    for (name, v) in worst.iter().take(5) {
        println!(
            "  {:>8.2} {name} scene {} routes {}/{} a {:?}->{:?} b {:?}->{:?} gap {:.2} overlap {:.2} shared {}",
            v.value,
            v.scene,
            v.route_a,
            v.route_b,
            (v.a.0.x, v.a.0.y),
            (v.a.1.x, v.a.1.y),
            (v.b.0.x, v.b.0.y),
            (v.b.1.x, v.b.1.y),
            v.gap,
            v.overlap,
            v.shared_port
        );
    }
}

/// Spacing ratchet per example: violating pairs and summed value (see `docs/layout-quality.md`,
/// "Spacing"). Values may fall below their recorded numbers; any increase fails.
const SPACING_BASELINE: &[(&str, usize, f64)] = &[
    ("activity", 0, 0.0),
    ("activity-fork", 0, 0.0),
    ("activity-notes", 0, 0.0),
    ("activity-repeat", 0, 0.0),
    ("activity-swimlanes", 0, 0.0),
    ("c4-component", 0, 0.0),
    ("c4-container", 0, 0.0),
    ("c4-context", 0, 0.0),
    ("class-packages", 0, 0.0),
    ("class-routing", 0, 0.0),
    ("classes", 0, 0.0),
    ("classes-extended", 0, 0.0),
    ("component-packages", 0, 0.0),
    ("components", 0, 0.0),
    ("cyclic-classes", 0, 0.0),
    ("endpoint-labels", 0, 0.0),
    ("mindmap", 0, 0.0),
    ("objects", 0, 0.0),
    ("sequence", 0, 0.0),
    ("sequence-dark", 0, 0.0),
    ("sequence-extended", 0, 0.0),
    ("sequence-groups", 0, 0.0),
    ("sequence-notes", 0, 0.0),
    ("sequence-numbering", 0, 0.0),
    ("sequence-order", 0, 0.0),
    ("sequence-parallel", 0, 0.0),
    ("sequence-spacers", 0, 0.0),
    ("state", 0, 0.0),
    ("usecase-boundary", 0, 0.0),
    ("usecases", 0, 0.0),
];

#[test]
fn examples_do_not_gain_spacing_violations() {
    use common::spacing::example_spacing;
    for &(name, pairs, value) in SPACING_BASELINE {
        let measured = example_spacing(name);
        assert!(
            measured.pairs <= pairs,
            "{name}: {} spacing violations exceed baseline {pairs}",
            measured.pairs
        );
        assert!(
            measured.value <= value + 0.01,
            "{name}: spacing value {:.2} exceeds baseline {value:.2}",
            measured.value
        );
    }
}

#[test]
fn every_example_has_a_spacing_baseline() {
    let recorded: Vec<String> = SPACING_BASELINE
        .iter()
        .map(|(n, _, _)| n.to_string())
        .collect();
    assert_eq!(recorded, example_names());
}

/// Spacing ratchet per reference fixture, keyed by repository-relative path. Same semantics as
/// `SPACING_BASELINE`: violating pairs and summed value, values may only fall.
const FIXTURE_SPACING_BASELINE: &[(&str, usize, f64)] = &[
    ("tests/reference/c4/c4-back-birel.puml", 0, 0.0),
    ("tests/reference/c4/c4-boundary-endpoints.puml", 0, 0.0),
    ("tests/reference/c4/c4-component.puml", 0, 0.0),
    ("tests/reference/c4/c4-container.puml", 0, 0.0),
    ("tests/reference/c4/c4-direction-hints.puml", 0, 0.0),
    ("tests/reference/c4/c4-escapes.puml", 0, 0.0),
    ("tests/reference/c4/c4-legend.puml", 0, 0.0),
    ("tests/reference/c4/c4-nested-boundaries.puml", 0, 0.0),
    ("tests/reference/c4/c4-person.puml", 0, 0.0),
    ("tests/reference/c4/c4-probe-legend-kinds.puml", 0, 0.0),
    ("tests/reference/c4/c4-probe-quote-escape.puml", 0, 0.0),
    ("tests/reference/c4/c4-probe-stereotype.puml", 0, 0.0),
    ("tests/reference/c4/c4-system.puml", 0, 0.0),
    (
        "tests/reference/graph-families/component-aliases.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/component-brackets.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/component-labels.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/component-reverse.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/component-self-parallel.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/component-topology.puml",
        0,
        0.0,
    ),
    ("tests/reference/graph-families/state-aliases.puml", 0, 0.0),
    ("tests/reference/graph-families/state-implicit.puml", 0, 0.0),
    ("tests/reference/graph-families/state-labels.puml", 0, 0.0),
    (
        "tests/reference/graph-families/state-pseudostates.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/graph-families/state-self-parallel.puml",
        0,
        0.0,
    ),
    ("tests/reference/graph-families/state-topology.puml", 0, 0.0),
    (
        "tests/reference/structural-expansion/object-aliases.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/object-escapes.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/object-fields.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/object-ownership.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/object-self-parallel.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/object-topology.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-aliases.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-direction.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-escapes.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-labels.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-self-parallel.puml",
        0,
        0.0,
    ),
    (
        "tests/reference/structural-expansion/usecase-topology.puml",
        0,
        0.0,
    ),
];

#[test]
fn fixtures_do_not_gain_spacing_violations() {
    use common::spacing::scene_spacing;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for &(path, pairs, value) in FIXTURE_SPACING_BASELINE {
        let measured = common::crossings::try_metric(&root.join(path), scene_spacing)
            .unwrap_or_else(|| panic!("{path} failed to render"));
        assert!(
            measured.pairs <= pairs,
            "{path}: {} spacing violations exceed baseline {pairs}",
            measured.pairs
        );
        assert!(
            measured.value <= value + 0.01,
            "{path}: spacing value {:.2} exceeds baseline {value:.2}",
            measured.value
        );
    }
}

#[test]
fn every_fixture_has_a_spacing_baseline() {
    let recorded: Vec<String> = FIXTURE_SPACING_BASELINE
        .iter()
        .map(|(p, _, _)| p.to_string())
        .collect();
    assert_eq!(recorded, reference_fixtures());
}

/// Value of the `MIN_PARALLEL_GAP` literal in layout source text. `None` unless exactly one
/// such line exists and its right-hand side parses as a float.
fn layout_parallel_gap_literal(source: &str) -> Option<f64> {
    let mut lines = source
        .lines()
        .filter(|l| l.contains("const MIN_PARALLEL_GAP: f64 ="));
    let line = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    let rhs = line.split_once('=')?.1;
    rhs.trim().trim_end_matches(';').trim().parse().ok()
}

/// The crate-private `MIN_PARALLEL_GAP` in `src/layout/graph_skip_cost.rs` cannot be imported
/// here, so its literal is read from the source and must equal `common::spacing::MIN_PARALLEL_GAP`.
#[test]
fn layout_parallel_gap_matches_spacing_metric() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/layout/graph_skip_cost.rs");
    let source = std::fs::read_to_string(&path).unwrap();
    let layout = layout_parallel_gap_literal(&source)
        .expect("exactly one `const MIN_PARALLEL_GAP: f64 = <literal>;` in graph_skip_cost.rs");
    assert_eq!(layout, common::spacing::MIN_PARALLEL_GAP);
}
