use super::capability_variant;

#[test]
fn converts_dotted_and_underscored_capability_to_variant() {
    assert_eq!(
        capability_variant("editor.buffers_write").expect("valid capability"),
        "EditorBuffersWrite"
    );
}

#[test]
fn rejects_uppercase_capability() {
    let error = capability_variant("Editor.Read").expect_err("uppercase capability");
    assert!(error.to_string().contains("invalid capability"), "{error}");
}

#[test]
fn rejects_empty_capability_segment() {
    let error = capability_variant("editor..read").expect_err("empty segment");
    assert!(error.to_string().contains("invalid capability"), "{error}");
}

#[test]
fn rejects_empty_capability() {
    let error = capability_variant("").expect_err("empty capability");
    assert!(error.to_string().contains("cannot be empty"), "{error}");
}
