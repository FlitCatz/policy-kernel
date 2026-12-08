use policy_acceptance::stage_fixture;
use std::fs;

#[cfg(unix)]
#[test]
fn rejects_symlinked_fixture_without_copying_external_content() {
    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    let examples = tmp.join("examples");
    fs::create_dir_all(examples.join("react-typescript")).unwrap();
    fs::write(tmp.join("private"), "private").unwrap();
    std::os::unix::fs::symlink(tmp.join("private"), examples.join("react-typescript/leak"))
        .unwrap();
    let target = tmp.join("consumer");
    assert!(stage_fixture(&examples.join("react-typescript"), &target).is_err());
    assert!(!target.join("leak").exists());
}

#[test]
fn rejects_destination_inside_fixture_tree_before_creating_it() {
    let tmp = tempfile::tempdir().unwrap();
    let examples = tmp.path().join("examples");
    fs::create_dir_all(examples.join("react-typescript")).unwrap();
    let target = examples.join("react-typescript/generated");
    // An invalid child destination must not recursively copy its own output.
    assert!(stage_fixture(&examples.join("react-typescript"), &target).is_err());
    assert!(!target.exists());
}
