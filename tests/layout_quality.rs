//! Definition tests for the layout-quality metrics in `common::quality`.
//!
//! Each test checks one definition on hand-built points or on a tiny inline source, so the
//! metric code cannot silently drift from the documented meaning.
mod common;
use common::crossings::edge_routes;
use common::quality::{
    count_bends, route_bends, route_length, scene_aspect, scene_surface, total_length,
};
use plantuml_rs::*;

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
