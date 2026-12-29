use serde_json::{Value, json};
use systems_core::components::{Contract, Usage};

fn sample() -> Value {
    serde_json::from_str(include_str!("../../examples/cards/contract.json")).unwrap()
}
fn parse(value: Value) -> Contract {
    serde_json::from_value(value).unwrap()
}
fn compare(old: Value, new: Value) -> Value {
    json!(parse(old).compare(&parse(new)).unwrap())
}
fn check(contract: Value, records: Value) -> Value {
    let calls: Vec<Usage> = serde_json::from_value(records).unwrap();
    json!(parse(contract).check_usage(&calls).unwrap())
}
fn slot() -> Value {
    let mut v = sample();
    v["components"]["card"]["slots"]["actions"] = json!({"allow":[]});
    v
}

#[test]
fn reorder_and_equivalent_implicit_mapping_are_unchanged() {
    let mut new = sample();
    let card = &mut new["components"]["card"];
    card["props"]["size"]["options"] = json!(["regular", "compact"]);
    card["bindings"]["react"]["props"]["size"] = json!("size");
    assert_eq!(compare(sample(), new), json!({"valid":true,"changes":[]}));
}

#[test]
fn narrowing_is_breaking_without_call_sites_and_adding_cases_needs_review() {
    let reduced: Value =
        serde_json::from_str(include_str!("../../examples/compatibility/candidate.json")).unwrap();
    let report = compare(sample(), reduced.clone());
    assert_eq!(report["valid"], false);
    assert_eq!(report["changes"][0]["field"], "props.size.options");
    assert_eq!(
        report["changes"][0]["before"],
        json!(["compact", "regular"])
    );
    assert_eq!(report["changes"][0]["after"], json!(["regular"]));
    assert_eq!(report["changes"][0]["severity"], "breaking");
    let reverse = compare(reduced, sample());
    assert_eq!(reverse["valid"], true);
    assert_eq!(reverse["changes"][0]["severity"], "review");
}

#[test]
fn framework_rename_is_specific_to_the_affected_consumer() {
    let mut old = sample();
    old["components"]["card"]["bindings"]["swiftui"] =
        json!({"name":"Card","props":{},"states":{},"slots":{}});
    let mut new = old.clone();
    new["components"]["card"]["bindings"]["react"]["props"]["icon"] = json!("graphic");
    let result = compare(old, new);
    assert_eq!(result["valid"], false);
    assert_eq!(result["changes"].as_array().unwrap().len(), 1);
    let change = &result["changes"][0];
    assert_eq!(change["target"], "react");
    assert_eq!(change["before"], "iconSrc");
    assert_eq!(change["after"], "graphic");
}

#[test]
fn classifies_optional_required_type_default_and_slot_changes() {
    let mut optional = slot();
    optional["components"]["card"]["props"]["count"] =
        json!({"type":"number","image":false,"options":[],"default":1,"required":false});
    let result = compare(slot(), optional.clone());
    assert_eq!(result["changes"][0]["severity"], "compatible");
    assert_eq!(compare(optional.clone(), slot())["valid"], false);
    let mut changed = optional.clone();
    changed["components"]["card"]["props"]["count"]["default"] = json!(2);
    assert_eq!(
        compare(optional.clone(), changed.clone())["changes"][0]["severity"],
        "review"
    );
    changed["components"]["card"]["props"]["count"] =
        json!({"type":"number","image":false,"options":[],"required":true});
    assert_eq!(compare(slot(), changed.clone())["valid"], false);
    assert_eq!(compare(optional.clone(), changed.clone())["valid"], false);
    changed["components"]["card"]["props"]["count"] =
        json!({"type":"boolean","image":false,"options":[],"required":false,"default":true});
    assert_eq!(compare(optional, changed)["valid"], false);
    for tighter in [json!({"allow":["icon"]}), json!({"allow":[],"max":1})] {
        let mut new = slot();
        new["components"]["card"]["slots"]["actions"] = tighter;
        assert_eq!(compare(slot(), new.clone())["valid"], false);
        assert_eq!(compare(new, slot())["valid"], true);
    }
}

#[test]
fn invalid_contracts_are_not_compared() {
    let mut bad = sample();
    bad["components"]["card"]["props"]["size"]["default"] = json!("missing");
    assert!(parse(sample()).compare(&parse(bad)).is_err());
    let mut bad = sample();
    bad["components"]["card"]["bindings"]["react"]["props"]["icon"] = json!("size");
    assert!(parse(bad).compare(&parse(sample())).is_err());
}

#[test]
fn usage_checks_names_required_inputs_states_and_slots_without_echoing_values() {
    let mut doc = slot();
    let card = &mut doc["components"]["card"];
    card["props"]["title"] = json!({"type":"string","image":false,"options":[],"required":true});
    card["slots"]["actions"] = json!({"allow":["icon"],"max":1});
    card["states"] = json!(["hover", "invalid"]);
    card["bindings"]["react"]["states"] = json!({"invalid":"isInvalid"});
    card["bindings"]["react"]["slots"] = json!({"actions":"children"});
    let report = check(
        doc,
        json!([
            {"component":"card","source":"ok","framework":"react","props":{"title":"Save","iconSrc":"private"},"states":["isInvalid"],"slots":{"children":["icon"]}},
            {"component":"card","source":"wrong","props":{"iconSrc":"private","size":"private"},"states":["open"],"slots":{"actions":["card",null],"other":[]}},
            {"component":"absent","source":"missing"},
            {"component":"card","source":"unchecked","framework":"unmapped"},
            {"component":"card","source":"runtime","props":{"title":{"$dynamic":true}}}
        ]),
    );
    assert_eq!(report["total"], 5);
    assert_eq!(report["passed"], 1);
    assert_eq!(report["failed"], 2);
    assert_eq!(report["unverified"], 2);
    assert_eq!(report["valid"], false);
    assert!(!report.to_string().contains("private"));
    for code in [
        "missing-prop",
        "bad-prop",
        "unknown-prop",
        "unknown-state",
        "slot-count",
        "slot-child",
        "unknown-slot",
        "unknown-component",
        "dynamic",
        "unknown-binding",
    ] {
        assert!(
            report["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["code"] == code),
            "{code}"
        );
    }
}

#[test]
fn zero_coverage_and_missing_locations_do_not_pass() {
    let contract = parse(sample());
    assert!(contract.check_usage(&[]).is_err());
    let calls: Vec<Usage> =
        serde_json::from_value(json!([{"component":"card","source":""}])).unwrap();
    assert!(contract.check_usage(&calls).is_err());
    assert_eq!(
        check(sample(), json!([{"component":"card","source":"default"}]))["valid"],
        true
    );
}
