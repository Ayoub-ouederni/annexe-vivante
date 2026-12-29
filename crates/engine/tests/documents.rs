//! The documents must name everything the engine can say.

use engine::formula::Function;
use engine::Reason;

fn document(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../../docs/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn every_refusal_is_explained() {
    let document = document("REFUSALS.md");
    let missing: Vec<&str> = Reason::ALL
        .iter()
        .map(|reason| reason.name())
        .filter(|name| !document.contains(&format!("| `{name}` |")))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(document.matches("\n| `").count(), Reason::ALL.len());
}

#[test]
fn every_function_is_listed() {
    let document = document("FORMAT.md");
    let names = Function::names().map(|name| String::from_utf8(name.to_vec()).unwrap());
    let missing: Vec<String> = names.filter(|name| !document.contains(&format!("`{name}`"))).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
