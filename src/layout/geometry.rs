//! Engine-neutral placed graph interface between layout engines and family renderers.
//!
//! Engines produce measured geometry ([`GraphGeometry`](super::graph_core::GraphGeometry) for
//! the orthogonal engine); family renderers consume only [`PlacedGraph`]: node envelopes,
//! cluster bands and routed edges with their label rectangles. Family renderers never touch
//! either engine's internals, so a future dot engine can supply the same placement.
use super::graph_core::GraphGeometry;
use super::graph_groups::GroupGeometry;
use crate::{Bounds, Point};
/// Routed points of one edge, independent of the engine that produced them.
///
/// The orthogonal engine emits axis-aligned [`Polyline`](Route::Polyline) routes.
/// `Spline` carries the dot engine's cubic Bézier segments (each an interior control
/// pair around its end point); family renderers reject it until they can draw it.
pub(crate) enum Route {
    Polyline(Vec<Point>),
    /// Constructed by the dot engine (a later slice); family renderers reject it until
    /// they can draw splines, so nothing builds it yet.
    #[allow(dead_code)]
    Spline {
        start: Point,
        segments: Vec<[Point; 3]>,
    },
}
/// One placed edge: its route plus the measured label rectangles the renderer draws.
pub(crate) struct PlacedEdge {
    pub route: Route,
    pub label: Option<Bounds>,
    pub from_label: Option<Bounds>,
    pub to_label: Option<Bounds>,
}
/// One placed cluster (package, composite state or boundary): its band and header
/// rectangles, in the engine's group order.
pub(crate) struct PlacedCluster {
    pub bounds: Bounds,
    pub header: Bounds,
}
/// Engine-neutral placement consumed by the six graph-family renderers. Node and edge
/// order matches the engine geometry the family passed in, including note nodes and
/// connectors appended after the family's own entries.
pub(crate) struct PlacedGraph {
    pub nodes: Vec<Bounds>,
    pub clusters: Vec<PlacedCluster>,
    pub edges: Vec<PlacedEdge>,
}
/// Adapts flat engine geometry: a flat graph has no groups, so clusters are empty.
pub(crate) fn from_directed(g: &GraphGeometry) -> PlacedGraph {
    placed(g, Vec::new())
}
/// Adapts grouped engine geometry, mapping each group frame to a cluster in order.
pub(crate) fn from_grouped(g: &GraphGeometry, frames: &[GroupGeometry]) -> PlacedGraph {
    let clusters = frames
        .iter()
        .map(|frame| PlacedCluster {
            bounds: frame.bounds,
            header: frame.header,
        })
        .collect();
    placed(g, clusters)
}
fn placed(g: &GraphGeometry, clusters: Vec<PlacedCluster>) -> PlacedGraph {
    PlacedGraph {
        nodes: g.nodes.clone(),
        clusters,
        edges: g
            .edges
            .iter()
            .map(|e| PlacedEdge {
                route: Route::Polyline(e.points.clone()),
                label: e.label,
                from_label: e.from_label,
                to_label: e.to_label,
            })
            .collect(),
    }
}
#[cfg(test)]
mod tests {
    use super::{Route, from_directed, from_grouped};
    use crate::Bounds;
    use crate::domain::scene::pt;
    use crate::layout::graph_core::{EdgeGeometry, GraphGeometry};
    use crate::layout::graph_groups::GroupGeometry;
    fn rect(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }
    #[test]
    fn from_directed_maps_edges_to_polyline_routes_and_labels() {
        let points = vec![pt(1.0, 2.0), pt(3.0, 4.0), pt(5.0, 7.5)];
        let label = rect(10.0, 11.0, 12.0, 13.0);
        let from_label = rect(14.0, 15.0, 16.0, 17.0);
        let to_label = rect(18.0, 19.0, 20.0, 21.0);
        let g = GraphGeometry {
            nodes: vec![rect(0.0, 0.0, 30.0, 40.0), rect(50.0, 60.0, 70.0, 80.0)],
            edges: vec![EdgeGeometry {
                points: points.clone(),
                label: Some(label),
                from_label: Some(from_label),
                to_label: Some(to_label),
            }],
        };
        let placed = from_directed(&g);
        assert_eq!(placed.nodes, g.nodes);
        assert!(placed.clusters.is_empty(), "flat graphs have no clusters");
        assert_eq!(placed.edges.len(), 1);
        let edge = &placed.edges[0];
        match &edge.route {
            Route::Polyline(p) => assert_eq!(p, &points),
            Route::Spline { .. } => panic!("expected a polyline route"),
        }
        assert_eq!(edge.label, Some(label));
        assert_eq!(edge.from_label, Some(from_label));
        assert_eq!(edge.to_label, Some(to_label));
    }
    #[test]
    fn from_directed_carries_absent_labels() {
        let g = GraphGeometry {
            nodes: vec![rect(0.0, 0.0, 10.0, 10.0)],
            edges: vec![EdgeGeometry {
                points: vec![pt(0.0, 0.0), pt(1.0, 1.0)],
                label: None,
                from_label: None,
                to_label: None,
            }],
        };
        let placed = from_directed(&g);
        assert!(matches!(&placed.edges[0].route, Route::Polyline(p) if p.len() == 2));
        assert_eq!(placed.edges[0].label, None);
        assert_eq!(placed.edges[0].from_label, None);
        assert_eq!(placed.edges[0].to_label, None);
    }
    #[test]
    fn from_grouped_maps_groups_to_clusters_in_order() {
        let g = GraphGeometry {
            nodes: vec![rect(0.0, 0.0, 10.0, 10.0)],
            edges: vec![],
        };
        let frames = vec![
            GroupGeometry {
                bounds: rect(1.0, 2.0, 30.0, 40.0),
                header: rect(5.0, 6.0, 20.0, 10.0),
            },
            GroupGeometry {
                bounds: rect(100.0, 200.0, 300.0, 400.0),
                header: rect(500.0, 600.0, 700.0, 800.0),
            },
        ];
        let placed = from_grouped(&g, &frames);
        assert_eq!(placed.nodes, g.nodes);
        assert_eq!(placed.clusters.len(), frames.len());
        for (cluster, frame) in placed.clusters.iter().zip(&frames) {
            assert_eq!(cluster.bounds, frame.bounds, "cluster bounds");
            assert_eq!(cluster.header, frame.header, "cluster header");
        }
    }
    #[test]
    fn from_grouped_without_groups_has_no_clusters() {
        let g = GraphGeometry {
            nodes: vec![rect(0.0, 0.0, 10.0, 10.0)],
            edges: vec![],
        };
        let placed = from_grouped(&g, &[]);
        assert!(placed.clusters.is_empty());
        assert_eq!(placed.nodes, g.nodes);
    }
}
