//! Regression guards for route crossings in `examples/diagrams`-style inline fixtures.
mod common;
use common::crossings::{count_crossings, edge_routes};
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
}

// Rank-skipping routes B->D and A->C (over the chain A->B->C->D) are declared in an order that
// the current skip-lane assignment resolves with one proper crossing between the two routes.
// They should be routed without crossing.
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
}
