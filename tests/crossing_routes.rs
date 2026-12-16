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
