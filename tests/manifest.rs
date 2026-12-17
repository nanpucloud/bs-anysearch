use bs_anysearch_engine::registry;
use serde_json::Value;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../manifest.proposed.json")).expect("manifest JSON")
}

#[test]
fn manifest_matches_process_contract() {
    let manifest = manifest();
    assert_eq!(manifest["id"], "bs-anysearch-source");
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest["abi"], "process");
    assert_eq!(manifest["protocol"], "boshu-plugin-v1");
    assert_eq!(manifest["entry"], "bin/bs-anysearch-engine");
    assert_eq!(manifest["compat"], ">=0.200");
    assert_eq!(manifest["provides"], serde_json::json!(["data_sources"]));
    assert_eq!(
        manifest["secrets"],
        serde_json::json!(["ANYSEARCH_API_KEY"])
    );
    assert_eq!(manifest["ui"]["primary_secret"], "ANYSEARCH_API_KEY");
    assert!(!manifest["topologies"]
        .as_array()
        .expect("topologies")
        .iter()
        .any(|item| item == "live"));
}

#[test]
fn query_capabilities_match_registry() {
    let manifest = manifest();
    let items = manifest["query_capabilities"]["special_data"]
        .as_array()
        .expect("special_data 查询能力");
    let mut declared: Vec<String> = items
        .iter()
        .map(|item| item["id"].as_str().expect("id").to_string())
        .collect();
    declared.sort();
    let mut expected: Vec<String> = registry::ALL
        .iter()
        .map(|value| value.to_string())
        .collect();
    expected.sort();
    assert_eq!(declared, expected);
}

#[test]
fn manifest_declares_no_data_capabilities() {
    let manifest = manifest();
    assert!(manifest.get("data_capabilities").is_none());
    assert_eq!(
        manifest["query_capabilities"]
            .as_object()
            .expect("query_capabilities")
            .len(),
        1
    );
}

#[test]
fn changelog_has_current_version() {
    let changelog = include_str!("../CHANGELOG.md");
    let expected = format!("## [{}]", env!("CARGO_PKG_VERSION"));
    assert!(changelog.contains(&expected));
}
