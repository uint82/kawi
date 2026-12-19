use super::*;

#[test]
fn renders_deprecated_maturity_with_replacement() {
    let rendered = maturity(&Maturity::Deprecated {
        since: 1,
        deprecated_since: 2,
        replacement: "new.method".to_owned(),
    });
    assert_eq!(rendered, "ApiMaturity::deprecated(1, 2, \"new.method\")");
}

#[test]
fn renders_stable_maturity() {
    let rendered = maturity(&Maturity::Stable { since: 4 });
    assert_eq!(rendered, "ApiMaturity::stable(4)");
}

#[test]
fn renders_experimental_maturity() {
    let rendered = maturity(&Maturity::Experimental { since: 16 });
    assert_eq!(rendered, "ApiMaturity::experimental(16)");
}
