#![cfg(feature = "cli")]
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
fn run(args: &[&std::ffi::OsStr], input: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_plantuml-rs"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn temp() -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let p = std::env::temp_dir().join(format!(
        "plantuml-rs-test-{}-{}",
        std::process::id(),
        N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}
const INPUT: &str = "@startuml\nA -> B: hello\n@enduml";
#[test]
fn stdin_file_help_and_errors() {
    let a = run(&[], INPUT);
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    assert!(a.stdout.starts_with(b"<svg"));
    for flag in ["--help", "--version"] {
        assert!(run(&[flag.as_ref()], "").status.success());
    }
    assert_eq!(run(&["--unknown".as_ref()], "").status.code(), Some(2));
    let d = temp();
    let p = d.join("space name.puml");
    std::fs::write(&p, INPUT).unwrap();
    assert_eq!(run(&[p.as_os_str()], "").stdout, a.stdout);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn json_diagnostics_and_no_output_on_invalid_block() {
    let d = temp();
    let o = d.join("out.svg");
    let result = run(
        &[
            "--diagnostics".as_ref(),
            "json".as_ref(),
            "-o".as_ref(),
            o.as_os_str(),
        ],
        "@startuml\nnonsense\n@enduml",
    );
    assert_eq!(result.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(v["code"], "UnsupportedFeature");
    assert!(!o.exists());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn source_collision_and_multiple_diagrams() {
    let d = temp();
    let p = d.join("source.puml");
    std::fs::write(&p, INPUT).unwrap();
    assert_eq!(
        run(&[p.as_os_str(), "-o".as_ref(), p.as_os_str()], "")
            .status
            .code(),
        Some(1)
    );
    assert_eq!(std::fs::read_to_string(&p).unwrap(), INPUT);
    let two = format!("{INPUT}\n{INPUT}");
    assert_eq!(run(&[], &two).status.code(), Some(1));
    let output = d.join("out");
    let result = run(&["--output-dir".as_ref(), output.as_os_str()], &two);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(output.join("stdin-0.svg").exists());
    assert!(output.join("stdin-1.svg").exists());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn include_roots_are_explicit_and_bounded() {
    let d = temp();
    std::fs::write(d.join("part.puml"), "A -> B: include").unwrap();
    let input = "@startuml\n!include part.puml\n@enduml";
    assert_eq!(run(&[], input).status.code(), Some(1));
    assert!(
        run(&["--include-root".as_ref(), d.as_os_str()], input)
            .status
            .success()
    );
    assert_eq!(
        run(
            &["--include-root".as_ref(), d.as_os_str()],
            "@startuml\n!include ../outside\n@enduml"
        )
        .status
        .code(),
        Some(1)
    );
    std::fs::remove_dir_all(d).unwrap();
}
#[cfg(unix)]
#[test]
fn non_utf8_paths_work() {
    use std::os::unix::ffi::OsStringExt;
    let d = temp();
    let p = d.join(std::ffi::OsString::from_vec(b"name-\xff.puml".to_vec()));
    std::fs::write(&p, INPUT).unwrap();
    assert!(run(&[p.as_os_str()], "").status.success());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn duplicate_destinations_and_late_io_failure_report_error() {
    let d = temp();
    let a = d.join("a");
    let b = d.join("b");
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let p = a.join("same.puml");
    let q = b.join("same.puml");
    std::fs::write(&p, INPUT).unwrap();
    std::fs::write(&q, INPUT).unwrap();
    let out = d.join("out");
    let result = run(
        &[
            p.as_os_str(),
            q.as_os_str(),
            "--output-dir".as_ref(),
            out.as_os_str(),
        ],
        "",
    );
    assert_eq!(result.status.code(), Some(1));
    let blocked = d.join("blocked");
    std::fs::write(&blocked, "file").unwrap();
    assert_eq!(
        run(
            &["--output-dir".as_ref(), blocked.join("child").as_os_str()],
            INPUT
        )
        .status
        .code(),
        Some(1)
    );
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn output_cannot_overwrite_nested_include() {
    let d = temp();
    let root = d.join("root.puml");
    let a = d.join("a.puml");
    let b = d.join("b.puml");
    std::fs::write(&root, "@startuml\n!include a.puml\n@enduml").unwrap();
    std::fs::write(&a, "!include b.puml").unwrap();
    std::fs::write(&b, "A -> B: keep me").unwrap();
    let r = run(
        &[
            root.as_os_str(),
            "--include-root".as_ref(),
            d.as_os_str(),
            "-o".as_ref(),
            b.as_os_str(),
        ],
        "",
    );
    assert_eq!(r.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "A -> B: keep me");
    std::fs::remove_dir_all(d).unwrap();
}
const INPUT_CLASS: &str = "@startuml\nclass A\nclass B\nA <|-- B\n@enduml";
#[cfg(not(feature = "dot-engine"))]
#[test]
fn layout_flag_dot_without_feature_is_diagnostic() {
    let result = run(
        &[
            "--diagnostics".as_ref(),
            "json".as_ref(),
            "--layout".as_ref(),
            "dot".as_ref(),
        ],
        INPUT_CLASS,
    );
    assert_eq!(result.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(v["code"], "UnsupportedFeature");
}
#[cfg(all(feature = "cli", feature = "dot-engine"))]
#[test]
fn layout_flag_dot_renders_with_bezier_paths() {
    let result = run(&["--layout".as_ref(), "dot".as_ref()], INPUT_CLASS);
    assert!(result.status.success());
    let svg = String::from_utf8_lossy(&result.stdout);
    assert!(svg.contains(" C"), "dot-mode class edges should be Béziers");
}
#[test]
fn layout_flag_rejects_unknown_values() {
    assert_eq!(
        run(&["--layout".as_ref(), "bogus".as_ref()], INPUT_CLASS)
            .status
            .code(),
        Some(2)
    );
}
#[test]
fn layout_flag_orthogonal_matches_default() {
    let default = run(&[], INPUT_CLASS);
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    let orthogonal = run(&["--layout".as_ref(), "orthogonal".as_ref()], INPUT_CLASS);
    assert!(orthogonal.status.success());
    assert_eq!(orthogonal.stdout, default.stdout);
}
