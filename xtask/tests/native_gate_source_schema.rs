use serde_json::{json, Value};

#[test]
fn native_source_schema_accepts_fixed_and_contextual_local_bindings() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../crates/policy-cli/schemas/native-source.schema.json"
    ))
    .unwrap();
    let expected_scope_schema: Value = serde_json::from_str(include_str!(
        "../../crates/policy-native-contracts/schemas/expected-scope-v1.schema.json"
    ))
    .unwrap();
    let registry = jsonschema::Registry::new()
        .add(
            "https://example.test/crates/policy-native-contracts/schemas/expected-scope-v1.schema.json",
            expected_scope_schema,
        )
        .unwrap()
        .prepare()
        .unwrap();
    let validator = jsonschema::draft202012::options()
        .with_base_uri("https://example.test/crates/policy-cli/schemas/native-source.schema.json")
        .with_registry(&registry)
        .build(&schema)
        .unwrap();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../crates/policy-cli/tests/fixtures/gate-local-signed.json"
    ))
    .unwrap();
    let mut source = fixture["policy"]["checks"][0]["source"].clone();
    assert!(validator.is_valid(&source), "legacy: {source}");

    let fixed = source["bindings"][0].clone();
    let contextual = json!({
        "id": "unit",
        "command": {"argv": ["native-test", {"$from": "pull_head_sha"}], "cwd": "."},
        "configuration": {"environment": {"LOCAL": "true"}},
        "parser": fixed["parser"],
    });
    for binding in [&fixed, &contextual] {
        source["local_bindings"] = json!([binding]);
        assert!(validator.is_valid(&source), "{source}");
    }
    for invalid in [Value::Null, json!([]), json!([fixed, fixed]), json!([{}])] {
        source["local_bindings"] = invalid;
        assert!(!validator.is_valid(&source), "{source}");
    }
}
