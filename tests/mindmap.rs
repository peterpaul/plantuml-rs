use plantuml_rs::adapters::{
    memory::{DenyIncludes, MemoryResolver},
    svg::SvgGenerator,
};
use plantuml_rs::*;
fn parse(source: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new("memory", source)],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()
}
#[test]
fn depth_markers_preserve_hierarchy_and_order() {
    let p = parse("@startmindmap map\n* Root\n** Left\n*** Leaf\n** Right\n@endmindmap").unwrap();
    let Diagram::MindMap(tree) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(
        tree.nodes
            .iter()
            .map(|n| (n.label.as_str(), n.parent))
            .collect::<Vec<_>>(),
        vec![
            ("Root", None),
            ("Left", Some(0)),
            ("Leaf", Some(1)),
            ("Right", Some(0))
        ]
    );
}
#[test]
fn malformed_depths_roots_and_delimiters_fail() {
    for text in [
        "** no root",
        "* root\n*** skipped",
        "* first\n* second",
        "*",
        "* root\nleft side",
    ] {
        assert!(
            parse(&format!("@startmindmap\n{text}\n@endmindmap")).is_err(),
            "{text}"
        );
    }
    assert_eq!(
        parse("@startmindmap\n* root\n@enduml").unwrap_err().code,
        DiagnosticCode::Syntax
    );
}
#[test]
fn mixed_document_uses_existing_output_adapter() {
    let artifacts = render_svg(
        "@startuml\nA -> B: hello\n@enduml\n@startmindmap\n* root\n** branch\n@endmindmap",
        &Options::default(),
    )
    .unwrap();
    assert_eq!(artifacts.len(), 2);
    assert!(String::from_utf8_lossy(&artifacts[1].bytes).contains("branch"));
}
#[test]
fn deep_and_wide_trees_are_iterative_and_inside_bounds() {
    for wide in [false, true] {
        let mut s = String::from("@startmindmap\n* root\n");
        for i in 1..1000 {
            s.push_str(&format!(
                "{} node {i}\n",
                "*".repeat(if wide { 2 } else { i + 1 })
            ));
        }
        s.push_str("@endmindmap");
        let p = parse(&s).unwrap().layout(&BundledFont).unwrap();
        let scene = &p.scenes()[0];
        let nodes: Vec<_> = scene
            .primitives()
            .iter()
            .filter_map(|p| {
                if let Primitive::Rect { bounds, role, .. } = p {
                    (role == "mindmap").then_some(*bounds)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(nodes.len(), 1000);
        for n in nodes {
            assert!(
                n.x + n.width <= scene.bounds().width && n.y + n.height <= scene.bounds().height
            );
        }
    }
}
#[test]
fn mindmap_budget_and_include_provenance_survive_stages() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "* root\n*** skipped")]);
    let err = Compiler::new(Options::default())
        .compile(
            vec![SourceDocument::new(
                "root",
                "@startmindmap\n!include a\n@endmindmap",
            )],
            &resolver,
            &BundledFont,
            &SvgGenerator,
        )
        .unwrap_err();
    assert_eq!(err.span.unwrap().source, "b");
    assert_eq!(err.context.len(), 2);
    let mut options = Options::default();
    options.limits.elements = 1;
    let err = render_svg(
        "@startmindmap\n* root\n** over budget\nunknown later\n@endmindmap",
        &options,
    )
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}

fn mindmap_of(source: &str) -> Result<MindMap, Diagnostic> {
    let p = parse(source)?;
    let Diagram::MindMap(tree) = &p.diagrams()[0].model else {
        panic!("family")
    };
    Ok(MindMap {
        nodes: tree
            .nodes
            .iter()
            .map(|n| TreeNode {
                label: n.label.clone(),
                parent: n.parent,
                side: n.side,
                style: n.style.clone(),
                span: n.span.clone(),
                context: n.context.clone(),
            })
            .collect(),
    })
}

fn laid_out_rects(source: &str) -> Vec<(String, Bounds)> {
    let p = parse(source).unwrap().layout(&BundledFont).unwrap();
    let scene = &p.scenes()[0];
    let rects: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "mindmap" => Some(*bounds),
            _ => None,
        })
        .collect();
    let labels = mindmap_of(source).unwrap();
    labels
        .nodes
        .iter()
        .map(|n| n.label.clone())
        .zip(rects)
        .collect()
}

fn rect_of(rects: &[(String, Bounds)], label: &str) -> Bounds {
    rects
        .iter()
        .find(|(l, _)| l == label)
        .unwrap_or_else(|| panic!("missing node {label}"))
        .1
}

const SIDES: &str = "@startmindmap\n* Root\n+ A\n++ A1\n- B\n-- B1\n--- B2\n+ C\n- D\n@endmindmap";

#[test]
fn side_inherits_from_depth_one_ancestor() {
    let tree = mindmap_of(SIDES).unwrap();
    assert_eq!(
        tree.nodes
            .iter()
            .map(|n| (n.label.as_str(), n.side))
            .collect::<Vec<_>>(),
        vec![
            ("Root", TreeSide::Root),
            ("A", TreeSide::Right),
            ("A1", TreeSide::Right),
            ("B", TreeSide::Left),
            ("B1", TreeSide::Left),
            ("B2", TreeSide::Left),
            ("C", TreeSide::Right),
            ("D", TreeSide::Left),
        ]
    );
    let star = mindmap_of("@startmindmap\n* root\n** a\n*** b\n@endmindmap").unwrap();
    assert!(star.nodes.iter().skip(1).all(|n| n.side == TreeSide::Right));
}

#[test]
fn left_side_children_have_smaller_x_than_root() {
    let rects = laid_out_rects(SIDES);
    let root = rect_of(&rects, "Root");
    for label in ["B", "B1", "B2", "D"] {
        let r = rect_of(&rects, label);
        assert!(r.x + r.width <= root.x, "{label} must be left of root");
    }
}

#[test]
fn right_side_children_have_larger_x() {
    let rects = laid_out_rects(SIDES);
    let root = rect_of(&rects, "Root");
    for label in ["A", "A1", "C"] {
        let r = rect_of(&rects, label);
        assert!(r.x >= root.x + root.width, "{label} must be right of root");
    }
    let a = rect_of(&rects, "A");
    let a1 = rect_of(&rects, "A1");
    assert!(a1.x > a.x + a.width, "A1 must be right of A");
    let b = rect_of(&rects, "B");
    let b1 = rect_of(&rects, "B1");
    assert!(b1.x + b1.width < b.x, "B1 must be left of B");
}

#[test]
fn sides_do_not_overlap_within_a_side() {
    let rects = laid_out_rects(SIDES);
    let overlaps = |a: &Bounds, b: &Bounds| {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    };
    let sides: [&[&str]; 2] = [&["A", "A1", "C"], &["B", "B1", "B2", "D"]];
    for side in sides {
        for (i, x) in side.iter().enumerate() {
            for y in &side[i + 1..] {
                let (bx, by) = (rect_of(&rects, x), rect_of(&rects, y));
                assert!(!overlaps(&bx, &by), "{x} overlaps {y}");
            }
        }
    }
}

#[test]
fn deep_left_tree_is_iterative() {
    let mut s = String::from("@startmindmap\n* root\n");
    for i in 1..1000 {
        s.push_str(&format!("{} node {i}\n", "-".repeat(i)));
    }
    s.push_str("@endmindmap");
    let p = parse(&s).unwrap().layout(&BundledFont).unwrap();
    let scene = &p.scenes()[0];
    let nodes: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "mindmap" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(nodes.len(), 1000);
    for n in nodes {
        assert!(n.x >= 0.0 && n.y >= 0.0);
        assert!(n.x + n.width <= scene.bounds().width && n.y + n.height <= scene.bounds().height);
    }
}

#[test]
fn mixed_or_misplaced_side_markers_are_syntax() {
    for text in [
        "* root\n** a\n+ b",
        "* root\n+ a\n** b",
        "* root\n- a\n++ b",
        "* root\n+ a\n-- b",
        "+ root",
    ] {
        let err = parse(&format!("@startmindmap\n{text}\n@endmindmap")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{text}");
    }
}

#[test]
fn unboxed_node_emits_no_rectangle() {
    let source = "@startmindmap\n* Root\n** _ Bare\n** Boxed\n@endmindmap";
    let tree = mindmap_of(source).unwrap();
    assert_eq!(tree.nodes[1].style, TreeNodeStyle::Unboxed);
    assert_eq!(tree.nodes[2].style, TreeNodeStyle::Boxed);
    let p = parse(source).unwrap().layout(&BundledFont).unwrap();
    let scene = &p.scenes()[0];
    let rects: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "mindmap" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 2, "only Root and Boxed have rectangles");
    let bare_text = scene
        .primitives()
        .iter()
        .find_map(|p| match p {
            Primitive::Text { position, text, .. } if text == "Bare" => Some(*position),
            _ => None,
        })
        .expect("unboxed label is drawn");
    let root = rects[0];
    assert!(bare_text.x >= root.x + root.width, "Bare is right of Root");
}

#[test]
fn fill_color_is_validated() {
    let err = mindmap_of("@startmindmap\n* Root\n** [#zzz] Bad\n@endmindmap").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
    assert!(err.message.contains("unsupported color"), "{}", err.message);

    let tree = mindmap_of("@startmindmap\n* Root\n** [#ff0000] Red\n@endmindmap").unwrap();
    assert_eq!(tree.nodes[1].style, TreeNodeStyle::Filled("#ff0000".into()));
    assert_eq!(tree.nodes[1].label, "Red");
    let p = parse("@startmindmap\n* Root\n** [#ff0000] Red\n@endmindmap")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let filled = p.scenes()[0].primitives().iter().any(|p| {
        matches!(p, Primitive::Rect { fill, role, .. } if role == "mindmap" && fill == "#ff0000")
    });
    assert!(filled, "filled node uses its own fill color");
}

#[test]
fn unboxed_and_filled_is_syntax() {
    for label in ["_[#red] Both", "_ [#red] Both", "[#red] _ Both"] {
        let err =
            mindmap_of(&format!("@startmindmap\n* Root\n** {label}\n@endmindmap")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{label}");
    }
}
