//! Sanity checks for the edge-crossing metric and its calibration on example diagrams.
mod common;
use common::crossings::{count_crossings, example_crossings};
use plantuml_rs::Point;

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

#[test]
fn two_edges_crossing_in_their_interiors_count_once() {
    let horizontal = vec![p(0.0, 50.0), p(100.0, 50.0)];
    let vertical = vec![p(50.0, 0.0), p(50.0, 100.0)];
    assert_eq!(count_crossings(&[horizontal, vertical]), 1);
}

#[test]
fn two_edges_that_do_not_cross_count_zero() {
    let upper = vec![p(0.0, 10.0), p(100.0, 10.0)];
    let lower = vec![p(50.0, 60.0), p(50.0, 100.0)];
    assert_eq!(count_crossings(&[upper, lower]), 0);
}

#[test]
fn shared_endpoint_and_t_touch_are_not_crossings() {
    let a = vec![p(0.0, 50.0), p(100.0, 50.0)];
    let shared = vec![p(100.0, 50.0), p(100.0, 100.0)];
    let touch = vec![p(50.0, 50.0), p(50.0, 100.0)];
    assert_eq!(count_crossings(&[a.clone(), shared]), 0);
    assert_eq!(count_crossings(&[a, touch]), 0);
}

#[test]
fn class_routing_matches_heuristic_baseline() {
    assert_eq!(example_crossings("class-routing"), 12);
}

#[test]
fn components_matches_heuristic_baseline() {
    assert_eq!(example_crossings("components"), 5);
}

#[test]
fn endpoint_labels_matches_heuristic_baseline() {
    assert_eq!(example_crossings("endpoint-labels"), 8);
}
