use plantuml_rs::adapters::{memory::DenyIncludes, svg::SvgGenerator};
use plantuml_rs::*;
use std::{hint::black_box, time::Instant};
fn sequence(n: usize) -> String {
    let mut s = String::from("@startuml\nparticipant A\nparticipant B\n");
    for i in 0..n {
        s.push_str(&format!("A -> B: message {i}\n"));
    }
    s.push_str("@enduml\n");
    s
}
fn graph(n: usize) -> String {
    let mut s = String::from("@startuml\n");
    for i in 0..n {
        s.push_str(&format!("class Node{i}\n"));
    }
    for i in 0..n {
        s.push_str(&format!("Node{i} --> Node{}: edge {i}\n", (i + 1) % n));
    }
    s.push_str("@enduml\n");
    s
}
fn mindmap(n: usize, deep: bool) -> String {
    let mut source = String::from("@startmindmap\n* root\n");
    for i in 1..n {
        source.push_str(&format!(
            "{} node {i}\n",
            "*".repeat(if deep { i + 1 } else { 2 })
        ));
    }
    source.push_str("@endmindmap\n");
    source
}
fn timed<P, T>(
    case: &str,
    stage: &str,
    input_size: usize,
    setup: impl Fn() -> P,
    work: impl Fn(P) -> T,
) {
    for _ in 0..5 {
        black_box(work(setup()));
    }
    let mut samples = Vec::new();
    for _ in 0..30 {
        let state = setup();
        let start = Instant::now();
        let result = work(state);
        let ns = start.elapsed().as_nanos() as u64;
        black_box(result);
        samples.push(ns);
    }
    let mut sorted = samples.clone();
    sorted.sort_unstable();
    println!(
        "{}",
        serde_json::json!({"case":case,"stage":stage,"input_bytes":input_size,"samples_ns":samples,"median_ns":sorted[15],"p95_ns":sorted[28]})
    );
}
fn main() {
    for (name, input) in [
        ("sequence-10", sequence(10)),
        ("sequence-100", sequence(100)),
        ("sequence-1000", sequence(1000)),
        ("cycle-100", graph(100)),
        ("mindmap-wide-1000", mindmap(1000, false)),
        ("mindmap-deep-1000", mindmap(1000, true)),
        (
            "state-100",
            include_str!("fixtures/graph-families/state-100.puml").to_owned(),
        ),
        (
            "state-1000",
            include_str!("fixtures/graph-families/state-1000.puml").to_owned(),
        ),
        (
            "component-100",
            include_str!("fixtures/graph-families/component-100.puml").to_owned(),
        ),
        (
            "component-1000",
            include_str!("fixtures/graph-families/component-1000.puml").to_owned(),
        ),
        (
            "object-100",
            include_str!("fixtures/structural-expansion/object-100.puml").to_owned(),
        ),
        (
            "object-1000",
            include_str!("fixtures/structural-expansion/object-1000.puml").to_owned(),
        ),
        (
            "usecase-100",
            include_str!("fixtures/structural-expansion/usecase-100.puml").to_owned(),
        ),
        (
            "usecase-1000",
            include_str!("fixtures/structural-expansion/usecase-1000.puml").to_owned(),
        ),
        ("c4-100", include_str!("fixtures/c4/c4-100.puml").to_owned()),
        (
            "c4-1000",
            include_str!("fixtures/c4/c4-1000.puml").to_owned(),
        ),
    ] {
        let options = Options::default();
        let loaded = || {
            Pipeline::new(
                vec![SourceDocument::new("bench", input.clone())],
                options.clone(),
            )
            .unwrap()
        };
        let expanded = || loaded().preprocess(&DenyIncludes).unwrap();
        let parsed = || expanded().parse().unwrap();
        let validated = || parsed().validate().unwrap();
        let laid_out = || validated().layout(&BundledFont).unwrap();
        let artifacts = render_svg(&input, &options).unwrap();
        println!(
            "{}",
            serde_json::json!({"case":name,"output_bytes":artifacts.iter().map(|a|a.bytes.len()).sum::<usize>(),"font":"Liberation Sans Regular","cache":"none"})
        );
        timed(name, "preprocess", input.len(), loaded, |s| {
            s.preprocess(&DenyIncludes).unwrap()
        });
        timed(name, "parse", input.len(), expanded, |s| s.parse().unwrap());
        timed(name, "validate", input.len(), parsed, |s| {
            s.validate().unwrap()
        });
        timed(name, "layout", input.len(), validated, |s| {
            s.layout(&BundledFont).unwrap()
        });
        timed(name, "svg", input.len(), laid_out, |s| {
            s.generate(&SvgGenerator).unwrap()
        });
        timed(
            name,
            "end-to-end",
            input.len(),
            || (),
            |_| render_svg(black_box(&input), &options).unwrap(),
        );
        timed(
            name,
            "staged-end-to-end",
            input.len(),
            || (),
            |_| {
                loaded()
                    .preprocess(&DenyIncludes)
                    .unwrap()
                    .parse()
                    .unwrap()
                    .validate()
                    .unwrap()
                    .layout(&BundledFont)
                    .unwrap()
                    .generate(&SvgGenerator)
                    .unwrap()
            },
        );
    }
    let argv = ["--output-dir", "out", "one.puml", "two.puml"].map(std::ffi::OsStr::new);
    timed(
        "cli-arguments",
        "parse-only-1000",
        0,
        || (),
        |_| {
            for _ in 0..1000 {
                black_box(plantuml_rs::cli::args::Args::parse_from(black_box(&argv)).unwrap());
            }
        },
    );
}
