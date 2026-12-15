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
