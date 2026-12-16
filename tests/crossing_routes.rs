//! Regression guards for route crossings in `examples/diagrams`-style inline fixtures.
mod common;
use common::crossings::{count_crossings, edge_routes, overlap_length};
use plantuml_rs::*;

fn routes(name: &str, source: &str) -> Vec<Vec<Point>> {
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
    pipeline.scenes().iter().flat_map(edge_routes).collect()
}

const PARALLEL_PAIR: &str = "@startuml
class Service
class Cache
Service --> Cache : first
Service --> Cache : second
@enduml
";

#[test]
fn parallel_edges_between_one_pair_do_not_cross() {
    let found = routes("parallel-pair", PARALLEL_PAIR);
    assert_eq!(found.len(), 2, "expected exactly two parallel edge routes");
    assert_eq!(count_crossings(&found), 0, "parallel edges must not cross");
    let overlap = overlap_length(&found);
    assert!(overlap == 0.0, "parallel edges overlap by {overlap}");
}

// Rank-skipping routes A->C and B->D share a gap with A left of B and C left of D, and the
// second route is declared first. Their tracks must be ordered by endpoint, so the routes nest
// without crossing; the remaining edges of this fixture reach their targets without crossings.
const SKIP_NEST: &str = "@startuml
class A
class B
class C
class D
class E
class F
A --> E
B --> D
A --> C
C --> E
B --> C
E --> F
D --> F
@enduml
";

#[test]
fn skip_routes_with_ordered_endpoints_do_not_cross() {
    let found = routes("skip-nest", SKIP_NEST);
    assert_eq!(
        count_crossings(&found),
        0,
        "skip routes must nest without crossing"
    );
    let overlap = overlap_length(&found);
    assert!(overlap == 0.0, "skip routes overlap by {overlap}");
}

// Rank-skipping routes B->D and A->C (over the chain A->B->C->D) interleave: on one side they
// must cross or run on top of each other, since B lies between A->C's lane and C. They should be
// routed without crossing and without a shared collinear stretch.
const SKIP_CROSS_CHAIN: &str = "@startuml
class A
class B
class C
class D
A --> B
B --> C
C --> D
B --> D
A --> C
@enduml
";

#[test]
fn skip_routes_sharing_a_lane_do_not_cross() {
    let found = routes("skip-cross-chain", SKIP_CROSS_CHAIN);
    assert_eq!(
        count_crossings(&found),
        0,
        "skip routes B->D and A->C must not cross in the shared lane"
    );
    // Crossings are not traded for edges drawn on top of each other.
    let overlap = overlap_length(&found);
    assert!(
        overlap == 0.0,
        "skip routes must not share a collinear stretch, overlap length {overlap}"
    );
}

// A rank-skipping route A->C and a self loop on B share the gap below B. The self loop leaves
// B's right side and returns through that gap, so the track order must keep the skip route's
// tracks from crossing or merging with the loop's track and column.
const SKIP_AND_SELF_LOOP: &str = "@startuml
class A
class B
class C
A --> C : skip
B --> B : self
A --> B
B --> C
@enduml
";

#[test]
fn skip_routes_do_not_cross_self_loops() {
    let found = routes("skip-self-loop", SKIP_AND_SELF_LOOP);
    assert_eq!(
        count_crossings(&found),
        0,
        "skip route crosses a self loop or another route"
    );
    let overlap = overlap_length(&found);
    assert!(overlap == 0.0, "routes overlap by {overlap}");
}

// Two adjacent classes whose x ranges overlap but whose ports differ: the wide top node's
// single attachment sits at its own midpoint (x 140) and the narrower bottom node's at its
// midpoint (x 84), so the route `AlphaWideName --> C` has two bends. Aligning both ports inside the overlap makes
// it a straight vertical route.
const OVERLAPPING_NODES: &str = "@startuml
class AlphaWideName
class B
class C
class DeeplyLongDestinationName
AlphaWideName --> C
B --> DeeplyLongDestinationName
@enduml
";

#[test]
fn overlapping_nodes_get_a_straight_route() {
    let pipeline = Pipeline::new(
        vec![SourceDocument::new(
            "overlapping-nodes",
            OVERLAPPING_NODES.to_string(),
        )],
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
    let scene = &pipeline.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    assert_eq!(nodes.len(), 4, "expected four class boxes");
    let found = edge_routes(scene);
    let route = found
        .iter()
        .find(|r| {
            common::on_boundary(&nodes[0], r[0])
                && common::on_boundary(&nodes[2], *r.last().unwrap())
        })
        .expect("route AlphaWideName --> C");
    common::assert_route(&nodes, route, 0, 2);
    let bends = common::quality::route_bends(route);
    assert_eq!(
        bends, 0,
        "AlphaWideName --> C has {bends} bends, expected a straight route: {route:?}"
    );
    assert_eq!(count_crossings(&found), 0, "routes cross");
    let overlap = overlap_length(&found);
    assert!(overlap == 0.0, "routes overlap by {overlap}");
    common::assert_labels_disjoint_and_clear(scene, &nodes, None);
}

// The self loop on Order returns up into the gap below Order. With no crossings either way, the
// track order must give the loop the track nearer its node, so its two vertical legs are short.
const SELF_LOOP_SHORT_SLOT: &str = "@startuml
class Order
class Payment
class Invoice
Order --> Payment
Payment --> Invoice
Invoice --> Order
Order --> Order : revise
@enduml
";

/// Total route length at `7a3d3f5`, where the track order ignores length.
const SELF_LOOP_HEAD_LENGTH: f64 = 716.7421875;

#[test]
fn self_loop_track_takes_the_short_slot() {
    let found = routes("self-loop-short-slot", SELF_LOOP_SHORT_SLOT);
    assert_eq!(count_crossings(&found), 0, "routes cross");
    let overlap = overlap_length(&found);
    assert!(overlap == 0.0, "routes overlap by {overlap}");
    let length = common::quality::total_length(&found);
    assert!(
        length < SELF_LOOP_HEAD_LENGTH - 1.0,
        "total route length {length} is not at least one unit below the HEAD value {SELF_LOOP_HEAD_LENGTH}"
    );
}

// The state example had two parallel near-overlaps between different routes before the spacing
// term of the track-order cost (gaps 5.57 and 2.67, value 201.41).
// Parallel routes must keep `MIN_PARALLEL_GAP`, so the layout must leave none of them.
#[test]
fn state_example_routes_keep_parallel_spacing() {
    let found = routes("state", include_str!("../examples/diagrams/state.puml"));
    let report = common::spacing::parallel_spacing(&found);
    assert_eq!(
        report.pairs,
        0,
        "parallel routes closer than {} units: {:?}",
        common::spacing::MIN_PARALLEL_GAP,
        report.violations
    );
}

// Parallel routes whose verticals sit in one gap without a rank-skipping route were never
// reordered by the track-order search, so they kept a near-overlap (`docs/layout-quality.md`,
// "Fixed-x spacing"). Each case below had at least one violating pair at HEAD.
fn assert_parallel_spacing(name: &str, source: &str) {
    let found = routes(name, source);
    let report = common::spacing::parallel_spacing(&found);
    assert_eq!(
        report.pairs,
        0,
        "{name}: parallel routes closer than {} units: {:?}",
        common::spacing::MIN_PARALLEL_GAP,
        report.violations
    );
}

#[test]
fn endpoint_labels_routes_keep_parallel_spacing() {
    assert_parallel_spacing(
        "endpoint-labels",
        include_str!("../examples/diagrams/endpoint-labels.puml"),
    );
}

#[test]
fn usecases_routes_keep_parallel_spacing() {
    assert_parallel_spacing(
        "usecases",
        include_str!("../examples/diagrams/usecases.puml"),
    );
}

#[test]
fn component_self_parallel_routes_keep_parallel_spacing() {
    assert_parallel_spacing(
        "component-self-parallel",
        include_str!("../tests/reference/graph-families/component-self-parallel.puml"),
    );
}

#[test]
fn object_self_parallel_routes_keep_parallel_spacing() {
    assert_parallel_spacing(
        "object-self-parallel",
        include_str!("../tests/reference/structural-expansion/object-self-parallel.puml"),
    );
}

/// Labels of one example under the owner rules (`docs/layout-quality.md`, Label clearance).
fn example_label_records(name: &str) -> Vec<common::labels::LabelRecord> {
    common::crossings::example_metric(&common::crossings::example_path(name), |scenes| {
        scenes
            .iter()
            .flat_map(|scene| common::labels::scene_label_report(scene).labels)
            .collect()
    })
}

fn label_named<'a>(
    labels: &'a [common::labels::LabelRecord],
    text: &str,
) -> &'a common::labels::LabelRecord {
    labels
        .iter()
        .find(|l| l.text == text)
        .unwrap_or_else(|| panic!("no label {text:?} in {labels:?}"))
}

/// `Gets account information from` (c4-context) sits in the band of its run, where edge 2's
/// port column passes through it at x 835. The clear position slides along the run.
#[test]
fn edge_label_slides_off_sibling_port_column() {
    let labels = example_label_records("c4-context");
    let l = label_named(&labels, "Gets account information from");
    assert_eq!(l.clarity, 0, "{l:?}");
    assert_eq!(l.adjacency, 0.0, "{l:?}");
}

/// `Signs in [JSON/HTTPS]` (c4-component) has a long run, and its label is anchored at the left
/// of the run, so it reaches edge 8's port column. It slides right within its run.
#[test]
fn long_run_label_slides_along_its_run() {
    let labels = example_label_records("c4-component");
    let l = label_named(&labels, "Signs in [JSON/HTTPS]");
    assert_eq!(l.clarity, 0, "{l:?}");
    assert!(l.adjacency <= 4.0, "{l:?}");
}

/// The own vertical of `contains` (objects) and `include` (usecases) runs through the label
/// rectangle. Both labels have a clear slide in their band at adjacency 0.
#[test]
fn label_is_not_crossed_by_its_own_route() {
    for (example, text) in [("objects", "contains"), ("usecases", "include")] {
        let labels = example_label_records(example);
        let l = label_named(&labels, text);
        assert_eq!(l.own_cross, 0, "{example}: {l:?}");
        assert_eq!(l.adjacency, 0.0, "{example}: {l:?}");
    }
}

/// Every label at adjacency 0 before the placement pass (`docs/layout-quality.md`, Label
/// clearance, S2) still touches its own route. Clarity wins over adjacency, but a label that
/// touches its own route must not leave it.
#[test]
fn label_touching_its_route_stays_touching() {
    const TOUCHING: &[(&str, &str)] = &[
        ("c4-container", "Corresponds"),
        ("c4-context", "Gets account information from"),
        ("class-routing", "second"),
        ("cyclic-classes", "produces"),
        ("cyclic-classes", "notifies"),
        ("cyclic-classes", "refund"),
        ("objects", "contains"),
        ("state", "error"),
        ("usecases", "include"),
    ];
    for &(example, text) in TOUCHING {
        let labels = example_label_records(example);
        let l = label_named(&labels, text);
        assert_eq!(l.adjacency, 0.0, "{example}: {l:?}");
    }
}

/// Endpoint labels `many` (class-routing, cyclic-classes) sit right of their port, where a sibling
/// port column passes. The mirror of the label on the other side of its port, in the same row,
/// is clear. (The first `many many many many` of endpoint-labels cannot be mirrored: its
/// 149-unit mirror would start left of the canvas, which the surface rule forbids.)
#[test]
fn endpoint_label_mirrors_off_sibling_ports() {
    for example in ["class-routing", "cyclic-classes"] {
        let labels = example_label_records(example);
        for l in labels.iter().filter(|l| l.text == "many") {
            assert_eq!(l.clarity, 0, "{example}: {l:?}");
        }
    }
}

/// Short-run edge labels `dispatch` (class-routing), `requests` (cyclic-classes) and
/// `Reads/writes [SQL]` (c4-container) are wider than their own run, and a sibling port column
/// passes their band. Beside their own vertical, within 6 units, they are clear (no route of
/// another edge touches them) and stay within adjacency 6 of their own route.
#[test]
fn short_run_label_moves_beside_its_vertical() {
    for (example, text) in [
        ("class-routing", "dispatch"),
        ("cyclic-classes", "requests"),
        ("c4-container", "Reads/writes [SQL]"),
    ] {
        let labels = example_label_records(example);
        let l = label_named(&labels, text);
        assert_eq!(l.clarity, 0, "{example}: {l:?}");
        assert!(l.adjacency <= 6.0, "{example}: {l:?}");
    }
}

/// `self` (endpoint-labels, source end of the self loop on `Parent`) sits at x 258, y 206, where
/// the loop's own vertical at x 270 runs through it (own cross). An endpoint label is measured to
/// its node, so the move must stay within the node cap: the label moves above its own terminal
/// stub (the loop leaves `Parent` at y 99.46), 4 units from the node, and is clear.
#[test]
fn endpoint_label_beside_its_terminal_clears_own_cross() {
    let labels = example_label_records("endpoint-labels");
    let l = label_named(&labels, "self");
    assert_eq!(l.own_cross, 0, "{l:?}");
    assert_eq!(l.clarity, 0, "{l:?}");
    assert!(l.adjacency <= 6.0, "{l:?}");
}

/// Endpoint labels of `endpoint-labels` whose owner is the target end of an edge into `ChildB` or
/// `ChildC`: `(text, owner node name, adjacency, clarity, own cross)`. The label records of a scene
/// follow the order of their first text, so each record is paired with its owner by that order.
fn target_child_labels() -> Vec<(String, String, f64, usize, usize)> {
    common::crossings::example_metric(
        &common::crossings::example_path("endpoint-labels"),
        |scenes| {
            let mut out = Vec::new();
            for scene in scenes {
                let report = common::labels::scene_label_report(scene);
                let prims = scene.primitives();
                let owners = scene.owners();
                let mut order: Vec<Owner> = Vec::new();
                for (i, prim) in prims.iter().enumerate() {
                    let label_owner = match (prim, owners[i]) {
                        (
                            Primitive::Text { .. },
                            Some(o @ (Owner::EdgeLabel(_) | Owner::EndpointLabel { .. })),
                        ) => Some(o),
                        _ => None,
                    };
                    if let Some(o) = label_owner.filter(|o| !order.contains(o)) {
                        order.push(o);
                    }
                }
                assert_eq!(order.len(), report.labels.len());
                let name_of = |n: usize| -> String {
                    prims
                        .iter()
                        .enumerate()
                        .find_map(|(i, p)| match (p, owners[i]) {
                            (Primitive::Text { text, .. }, Some(Owner::Node(m))) if m == n => {
                                Some(text.clone())
                            }
                            _ => None,
                        })
                        .unwrap_or_default()
                };
                for (owner, l) in order.iter().zip(&report.labels) {
                    if let Owner::EndpointLabel {
                        end: EdgeEnd::Target,
                        node: Some(n),
                        ..
                    } = owner
                    {
                        let name = name_of(*n);
                        if name == "ChildB" || name == "ChildC" {
                            out.push((l.text.clone(), name, l.adjacency, l.clarity, l.own_cross));
                        }
                    }
                }
            }
            out
        },
    )
}

/// The target-end labels `1` (ChildB) and `1..*` (ChildC) of `endpoint-labels` sit beside their
/// child box: within 6 units of it, clear of every other route and own-route free. At HEAD they
/// sit 40 to 50 units above their boxes although the space beside the boxes is free.
#[test]
fn target_labels_of_children_sit_beside_their_box() {
    let found = target_child_labels();
    assert_eq!(found.len(), 2, "{found:?}");
    for (text, name, adjacency, clarity, own_cross) in &found {
        assert!(*adjacency <= 6.0, "{text} at {name}: adjacency {adjacency}");
        assert_eq!(*clarity, 0, "{text} at {name}");
        assert_eq!(*own_cross, 0, "{text} at {name}");
    }
}
