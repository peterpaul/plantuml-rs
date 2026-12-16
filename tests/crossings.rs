//! Sanity checks for the edge-crossing metric and its calibration on example diagrams.
mod common;
use common::crossings::{count_crossings, example_crossings, overlap_length};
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
fn collinear_overlap_of_two_edges_is_measured_by_length() {
    let a = vec![p(0.0, 0.0), p(0.0, 100.0), p(80.0, 100.0)];
    let b = vec![p(-40.0, 60.0), p(0.0, 60.0), p(0.0, 130.0)];
    assert_eq!(count_crossings(&[a.clone(), b.clone()]), 0);
    assert!((overlap_length(&[a, b]) - 40.0).abs() < 1e-9);
}

#[test]
fn touching_and_shared_terminal_segments_are_not_overlaps() {
    let a = vec![p(0.0, 0.0), p(0.0, 50.0)];
    let end_to_end = vec![p(0.0, 50.0), p(0.0, 90.0)];
    let parallel = vec![p(10.0, 0.0), p(10.0, 50.0)];
    // Two routes converging on one port along the same final stub.
    let into_port = vec![p(30.0, 0.0), p(0.0, 0.0), p(0.0, 50.0)];
    assert_eq!(overlap_length(&[a.clone(), end_to_end]), 0.0);
    assert_eq!(overlap_length(&[a.clone(), parallel]), 0.0);
    assert_eq!(overlap_length(&[a, into_port]), 0.0);
}

#[test]
fn class_routing_matches_heuristic_baseline() {
    assert_eq!(example_crossings("class-routing"), 2);
}

#[test]
fn components_matches_heuristic_baseline() {
    assert_eq!(example_crossings("components"), 1);
}

#[test]
fn endpoint_labels_matches_heuristic_baseline() {
    assert_eq!(example_crossings("endpoint-labels"), 8);
}
