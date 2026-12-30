//! Scene owners: every text and every edge route of every example and reference fixture is owned,
//! and owner assignment is deterministic. Owners are analysis metadata and never reach SVG.
mod common;

use common::crossings::route_indices;
use plantuml_rs::adapters::memory::DenyIncludes;
use plantuml_rs::*;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Every `.puml` file under `examples/diagrams` and `tests/reference`, sorted by path.
/// The `dot-engine` subdirectory of `tests/reference` is excluded: those fixtures are
/// dot-engine reference material, not orthogonal quality fixtures.
fn fixtures() -> Vec<PathBuf> {
    fn walk(dir: &Path, skip_dir: Option<&str>, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                let skipped = skip_dir.is_some_and(|s| path.file_name().is_some_and(|n| n == s));
                if !skipped {
                    walk(&path, skip_dir, out);
                }
            } else if path.extension().is_some_and(|x| x == "puml") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(ROOT).join("examples/diagrams"), None, &mut out);
    walk(
        &Path::new(ROOT).join("tests/reference"),
        Some("dot-engine"),
        &mut out,
    );
    out
}

/// Lays out `path` and applies `f` to its scenes; `None` when a stage reports a diagnostic.
fn with_scenes<T>(path: &Path, f: impl FnOnce(&[Scene]) -> T) -> Option<T> {
    let name = path.file_stem()?.to_str()?.to_string();
    let source = std::fs::read_to_string(path).ok()?;
    let pipeline = Pipeline::new(vec![SourceDocument::new(name, source)], Options::default())
        .ok()?
        .preprocess(&DenyIncludes)
        .ok()?
        .parse()
        .ok()?
        .validate()
        .ok()?
        .layout(&BundledFont)
        .ok()?;
    Some(f(pipeline.scenes()))
}

/// Applies `check` to every fixture that lays out, passing its repository-relative path.
fn for_each_fixture(mut check: impl FnMut(&str, &[Scene])) -> usize {
    let mut laid_out = 0;
    for path in fixtures() {
        let rel = path.strip_prefix(ROOT).unwrap().display().to_string();
        if with_scenes(&path, |scenes| check(&rel, scenes)).is_some() {
            laid_out += 1;
        }
    }
    laid_out
}

/// Applies `f` to the first scene of the fixture at `rel`, which must lay out.
fn first_scene<T>(rel: &str, f: impl FnOnce(&Scene) -> T) -> T {
    with_scenes(&Path::new(ROOT).join(rel), |scenes| f(&scenes[0]))
        .unwrap_or_else(|| panic!("{rel} failed to lay out"))
}

/// Every owner of the text primitives whose content is `text`, in primitive order.
fn owners_of_text(scene: &Scene, text: &str) -> Vec<Option<Owner>> {
    scene
        .primitives()
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Primitive::Text { text: t, .. } if t == text => Some(scene.owner(i)),
            _ => None,
        })
        .collect()
}

/// Bounds of the first rectangle owned by `Node(node)`.
fn node_box(scene: &Scene, node: usize) -> Bounds {
    scene
        .primitives()
        .iter()
        .enumerate()
        .find_map(|(i, p)| match p {
            Primitive::Rect { bounds, .. } if scene.owner(i) == Some(Owner::Node(node)) => {
                Some(*bounds)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no rectangle owned by Node({node})"))
}

fn on_border(b: &Bounds, p: Point) -> bool {
    const E: f64 = 0.01;
    let in_x = p.x >= b.x - E && p.x <= b.x + b.width + E;
    let in_y = p.y >= b.y - E && p.y <= b.y + b.height + E;
    (in_x && ((p.y - b.y).abs() < E || (p.y - b.y - b.height).abs() < E))
        || (in_y && ((p.x - b.x).abs() < E || (p.x - b.x - b.width).abs() < E))
}

#[test]
fn every_fixture_lays_out() {
    let total = fixtures().len();
    let laid_out = for_each_fixture(|_, _| {});
    assert_eq!(laid_out, total, "some fixtures did not lay out");
}

#[test]
fn every_text_has_an_owner() {
    let mut unowned = Vec::new();
    for_each_fixture(|rel, scenes| {
        for scene in scenes {
            for (i, prim) in scene.primitives().iter().enumerate() {
                if let Primitive::Text { text, .. } = prim
                    && scene.owner(i).is_none()
                {
                    unowned.push(format!("{rel}: {text:?} (primitive {i})"));
                }
            }
        }
    });
    assert!(unowned.is_empty(), "unowned text:\n{}", unowned.join("\n"));
}

/// Bounds of the union of every primitive owned by `Node(node)`.
fn node_extent(scene: &Scene, node: usize) -> Option<Bounds> {
    scene
        .primitives()
        .iter()
        .enumerate()
        .filter(|(i, _)| scene.owner(*i) == Some(Owner::Node(node)))
        .map(|(_, p)| p.bounds())
        .reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            let right = (a.x + a.width).max(b.x + b.width);
            let bottom = (a.y + a.height).max(b.y + b.height);
            Bounds {
                x,
                y,
                width: right - x,
                height: bottom - y,
            }
        })
}

/// Every polyline route is an edge or note route, or a decoration drawn inside the node it is
/// owned by (cylinder and queue arcs, actor figures). Decorations are not edges, so they are
/// checked against their node's geometry instead.
#[test]
fn every_edge_route_is_owned_by_an_edge_or_note() {
    const TOLERANCE: f64 = 0.5;
    let mut bad = Vec::new();
    for_each_fixture(|rel, scenes| {
        for scene in scenes {
            for (i, points) in route_indices(scene.primitives()) {
                match scene.owner(i) {
                    Some(Owner::Edge(_) | Owner::Note(_)) => {}
                    Some(Owner::Node(node)) => {
                        let extent = node_extent(scene, node);
                        let inside = extent.is_some_and(|b| {
                            points.iter().all(|p| {
                                p.x >= b.x - TOLERANCE
                                    && p.x <= b.x + b.width + TOLERANCE
                                    && p.y >= b.y - TOLERANCE
                                    && p.y <= b.y + b.height + TOLERANCE
                            })
                        });
                        if !inside {
                            bad.push(format!(
                                "{rel}: decoration route at primitive {i} leaves Node({node})"
                            ));
                        }
                    }
                    other => bad.push(format!("{rel}: route at primitive {i} owned by {other:?}")),
                }
            }
        }
    });
    assert!(
        bad.is_empty(),
        "routes without an owner:\n{}",
        bad.join("\n")
    );
}

#[test]
fn class_routing_labels_name_their_relation() {
    let rel = "examples/diagrams/class-routing.puml";
    first_scene(rel, |scene| {
        assert_eq!(
            owners_of_text(scene, "dispatch"),
            [Some(Owner::EdgeLabel(0))]
        );
        assert_eq!(
            owners_of_text(scene, "records"),
            [Some(Owner::EdgeLabel(5))]
        );
        assert_eq!(
            owners_of_text(scene, "1"),
            [Some(Owner::EndpointLabel {
                edge: 5,
                end: EdgeEnd::Source,
                node: Some(2),
            })],
            "cardinality at the Repository end of relation 5"
        );
        assert_eq!(
            owners_of_text(scene, "many"),
            [Some(Owner::EndpointLabel {
                edge: 5,
                end: EdgeEnd::Target,
                node: Some(4),
            })],
            "cardinality at the Audit end of relation 5"
        );
        assert_eq!(
            owners_of_text(scene, "Class routing stress"),
            [Some(Owner::Title)]
        );

        // The route owned by relation 0 starts on Gateway's border and ends on Service's border.
        let (_, points) = route_indices(scene.primitives())
            .into_iter()
            .find(|(i, _)| scene.owner(*i) == Some(Owner::Edge(0)))
            .expect("relation 0 has a route");
        assert!(
            on_border(&node_box(scene, 0), points[0]),
            "start {points:?}"
        );
        assert!(
            on_border(&node_box(scene, 1), *points.last().unwrap()),
            "end {points:?}"
        );
    });
}

#[test]
fn node_and_group_texts_are_owned_by_them() {
    let group_texts = first_scene("examples/diagrams/class-packages.puml", |scene| {
        scene
            .primitives()
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                matches!(p, Primitive::Text { .. })
                    && matches!(scene.owner(*i), Some(Owner::Group(_)))
            })
            .count()
    });
    assert!(
        group_texts > 0,
        "class-packages has no text owned by a Group"
    );

    let actor = first_scene("examples/diagrams/usecases.puml", |scene| {
        owners_of_text(scene, "Customer")
    });
    assert!(
        actor.iter().any(|o| matches!(o, Some(Owner::Node(_)))),
        "usecase actor Customer is not a Node: {actor:?}"
    );

    let participants = first_scene("examples/diagrams/sequence.puml", |scene| {
        scene
            .primitives()
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                matches!(p, Primitive::Text { .. })
                    && matches!(scene.owner(*i), Some(Owner::Node(_)))
            })
            .count()
    });
    assert!(participants > 0, "no sequence participant text is a Node");

    let note_texts = first_scene("examples/diagrams/sequence-notes.puml", |scene| {
        scene
            .primitives()
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                matches!(p, Primitive::Text { .. })
                    && matches!(scene.owner(*i), Some(Owner::Note(_)))
            })
            .count()
    });
    assert!(note_texts > 0, "no note text is a Note");
}

#[test]
fn owners_are_deterministic() {
    for rel in [
        "examples/diagrams/class-routing.puml",
        "examples/diagrams/c4-container.puml",
    ] {
        let owners = || first_scene(rel, |s| s.owners().to_vec());
        assert_eq!(owners(), owners(), "{rel}");
    }
}
