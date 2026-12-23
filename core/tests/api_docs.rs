//! كل أمر في `api.rs` يجب أن يكون موثّقاً في `docs/API.md`، ولا يبقى فيه أمر حُذف.
//! Every command in `api.rs` must be documented in `docs/API.md`, and removed commands must not stay there.

use std::collections::BTreeSet;

const CODE: &str = include_str!("../src/api.rs");
const DOCS: &str = include_str!("../../docs/API.md");

/// Command names in `call_inner` and `run`: the quoted patterns of every arm of their `match cmd`.
/// An arm is a line at the first level of the match (12 spaces) that starts with `"` or `|`.
fn commands() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for start in ["fn call_inner(", "fn run("] {
        let body = &CODE[CODE.find(start).unwrap_or_else(|| panic!("no `{start}` in api.rs"))..];
        let body = &body[..body.find("\n    }\n").unwrap()];
        for line in body.lines() {
            let Some(arm) = line.strip_prefix("            ").filter(|l| l.starts_with(['"', '|'])) else { continue };
            let pattern = arm.split("=>").next().unwrap().split(" if ").next().unwrap();
            out.extend(pattern.split('"').skip(1).step_by(2).map(str::to_string));
        }
    }
    out
}

/// One section per command: `### \`name\`` up to the next heading.
fn sections() -> Vec<(String, &'static str)> {
    let mut out = vec![];
    for part in DOCS.split("\n### `").skip(1) {
        let (name, body) = part.split_once("`\n").expect("a command heading is ### `name`");
        out.push((name.to_string(), body.split("\n## ").next().unwrap()));
    }
    out
}

#[test]
fn every_command_is_documented() {
    let code = commands();
    // حارس على القراءة نفسها: لو تغيّر شكل الكود فلم يُقرأ منه إلا القليل يفشل هنا، لا ينجح صامتاً
    assert!(code.len() > 100 && code.contains("status") && code.contains("sale") && code.contains("report"), "commands were not read from api.rs: {code:?}");
    let docs: BTreeSet<String> = sections().into_iter().map(|(n, _)| n).collect();
    let missing: Vec<_> = code.difference(&docs).collect();
    assert!(missing.is_empty(), "add these commands to docs/API.md (### `name`): {missing:?}");
    let extra: Vec<_> = docs.difference(&code).collect();
    assert!(extra.is_empty(), "docs/API.md describes commands that are not in api.rs: {extra:?}");
}

#[test]
fn every_section_is_complete() {
    let mut seen = BTreeSet::new();
    for (name, body) in sections() {
        assert!(seen.insert(name.clone()), "`{name}` is documented twice");
        for part in ["- **Permission:** ", "- **Input:**", "- **Returns:** ", "**Example**"] {
            assert!(body.contains(part), "`{name}` in docs/API.md has no {part}");
        }
        let examples: Vec<_> = body.split("```json\n").skip(1).map(|e| e.split("```").next().unwrap()).collect();
        assert_eq!(examples.len(), 2, "`{name}` needs an example request and its reply");
        for e in examples {
            serde_json::from_str::<serde_json::Value>(e).unwrap_or_else(|err| panic!("example of `{name}` is not JSON: {err}\n{e}"));
        }
        assert!(DOCS.contains(&format!("[`{name}`](#{name})")), "`{name}` is not in the table under «All commands»");
    }
}
