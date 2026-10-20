use plantuml_rs::cli::{args::Args, run};
fn main() {
    let args = Args::parse();
    if let Err(error) = run(&args) {
        if args.diagnostics == "json" {
            let span=error.span.as_ref().map(|s|serde_json::json!({"source":s.source,"line":s.line,"column":s.column,"start":s.start,"end":s.end}));
            let context:Vec<_>=error.context.iter().map(|c|serde_json::json!({"message":c.message,"source":c.span.as_ref().map(|s|&s.source),"line":c.span.as_ref().map(|s|s.line)})).collect();
            eprintln!(
                "{}",
                serde_json::json!({"code":format!("{:?}",error.code),"message":error.message,"span":span,"context":context})
            );
        } else {
            eprintln!("{error}");
        }
        std::process::exit(1);
    }
}
