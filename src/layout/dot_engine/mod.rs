//! svek DOT emission for the dot-engine layout path.
//!
//! [`class::emit`] reproduces the pinned reference jar's `svek.dot` string for class
//! diagrams and [`state::emit`] for state diagrams, so `graphviz-pure` produces
//! PlantUML-exact geometry (see `tests/reference/dot-engine/EVIDENCE.md`, "Task 6
//! findings" and "State-diagram probes"). [`normalize_dot`]
//! implements the design spec's DOT-equality allowlist: the `digraph` name and the
//! incrementing color-index counter are the only environment/state-dependent fields,
//! and every geometry-relevant attribute still compares exactly.

// `normalize_dot` is exercised only by the fixture parity tests; the layout entry
// point is consumed by `layout::graph` under the `dot-engine` feature.
#![allow(dead_code)]

pub(crate) mod c4;
pub(crate) mod class;
pub(crate) mod common;
pub(crate) mod component;
pub(crate) mod notes;
pub(crate) mod object;
pub(crate) mod state;
pub(crate) mod usecase;

/// Canonical digraph name recorded by the reference probe.
const CANONICAL_GRAPH_NAME: &str = "unix";

/// Normalizes a svek DOT string for byte-for-byte equality comparison, per the
/// design spec's recorded allowlist:
///
/// - the `digraph` name is rewritten to [`CANONICAL_GRAPH_NAME`];
/// - counter-derived tokens are erased to fixed placeholders: node uids `shNNNN`
///   become `sh`, cluster ids `clusterNNN` become `cluster`, and six-digit hex
///   colors become `#......`.
///
/// Everything else — node/cluster geometry, edge attributes, label TABLE dimensions —
/// compares exactly. Both sides of a parity comparison pass through this function, so
/// the placeholders cancel; the normalization exists so an environment-dependent
/// digraph name or color counter cannot break DOT equality.
///
/// Token matching is ASCII-only: UTF-8 continuation bytes are never ASCII, so a
/// multi-byte character can never be split by a replacement.
pub(crate) fn normalize_dot(dot: &str) -> String {
    let mut out = String::with_capacity(dot.len());
    let mut rest = dot;
    while let Some(ch) = rest.chars().next() {
        if rest.starts_with("digraph ") {
            out.push_str("digraph ");
            out.push_str(CANONICAL_GRAPH_NAME);
            rest = &rest["digraph ".len()..];
            let name_end = rest
                .find(|c: char| c.is_whitespace() || c == '{')
                .unwrap_or(rest.len());
            rest = &rest[name_end..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("sh") {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 {
                out.push_str("sh");
                rest = &after[digits..];
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("cluster") {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 {
                out.push_str("cluster");
                rest = &after[digits..];
                continue;
            }
        }
        if ch == '#' {
            let hex = rest
                .bytes()
                .skip(1)
                .take_while(u8::is_ascii_hexdigit)
                .count();
            if hex == 6 {
                out.push_str("#......");
                rest = &rest[7..];
                continue;
            }
        }
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::normalize_dot;

    #[test]
    fn digraph_name_is_canonicalized() {
        assert_eq!(
            normalize_dot("digraph myname {\n}\n"),
            "digraph unix {\n}\n"
        );
    }

    #[test]
    fn counter_derived_tokens_are_erased() {
        let dot = "sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#00000B\",label=<<TABLE BGCOLOR=\"#00000C\" FIXEDSIZE=\"TRUE\" WIDTH=\"50\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\nsubgraph cluster6p0 {label=\"\";subgraph cluster6 {style=solid;color=\"#000006\";";
        let normalized = normalize_dot(dot);
        assert!(normalized.contains("sh->sh["));
        assert!(normalized.contains("color=\"#......\""));
        assert!(normalized.contains("BGCOLOR=\"#......\""));
        assert!(normalized.contains("subgraph clusterp0 {"));
        assert!(normalized.contains("subgraph cluster {"));
        // geometry survives normalization untouched
        assert!(normalized.contains("WIDTH=\"50\" HEIGHT=\"18\""));
        assert!(normalized.contains("minlen=1"));
    }

    #[test]
    fn non_token_text_is_preserved_verbatim() {
        let dot = "digraph unix {\n# comment with café naïve\nnodesep=0.486111;\n}\n";
        assert_eq!(normalize_dot(dot), dot);
    }

    #[test]
    fn attribute_words_are_not_confused_with_tokens() {
        // `shape=rect` starts with "sh" but has no digits; `#` alone is not a color.
        let dot = "sh [shape=rect,label=\"\",width=1.0,height=1.0,color=\"#abc\"];\n";
        assert_eq!(
            normalize_dot(dot),
            "sh [shape=rect,label=\"\",width=1.0,height=1.0,color=\"#abc\"];\n"
        );
    }
}
