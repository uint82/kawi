use std::fs;

#[cfg(not(feature = "wasm"))]
use super::run;
use super::{files, temp_root};

#[test]
fn discovery_sorts_json_files_and_ignores_other_entries() {
    let root = temp_root("discover");
    let tests = root.join("tests");
    fs::create_dir_all(tests.join("folder.json")).unwrap();
    fs::write(tests.join("b.json"), "{}").unwrap();
    fs::write(tests.join("a.json"), "{}").unwrap();
    fs::write(tests.join("notes.txt"), "ignored").unwrap();

    let found = files::discover(&root).unwrap();
    assert_eq!(found, vec![tests.join("a.json"), tests.join("b.json")]);
    assert_eq!(files::default_name(&found[0]).unwrap(), "a");
    assert_eq!(files::read_case(&found[0]).unwrap(), "{}");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn discovery_reports_missing_and_empty_test_directories() {
    let root = temp_root("missing");
    assert_eq!(
        files::discover(&root).unwrap_err().to_string(),
        format!(
            "cannot read test directory {}",
            root.join("tests").display()
        )
    );

    fs::create_dir_all(root.join("tests")).unwrap();
    assert_eq!(
        files::discover(&root).unwrap_err().to_string(),
        format!("no test cases found in {}", root.join("tests").display())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn read_case_reports_unreadable_files() {
    let path = temp_root("missing-case").join("gone.json");
    assert_eq!(
        files::read_case(&path).unwrap_err().to_string(),
        format!("cannot read {}", path.display())
    );
}

#[cfg(not(feature = "wasm"))]
#[test]
fn run_validates_arguments_before_requiring_wasm() {
    let args = vec!["--watch".to_string()];
    assert_eq!(
        run(&args).unwrap_err().to_string(),
        "unexpected argument: --watch"
    );
    assert_eq!(
        run(&[]).unwrap_err().to_string(),
        "plugin test requires the wasm feature"
    );
}
