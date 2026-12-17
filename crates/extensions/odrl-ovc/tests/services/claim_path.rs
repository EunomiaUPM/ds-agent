//! The paths claims are named with.

use odrl_ovc::claims::path::ClaimPath;
use serde_json::json;

/// The profile's own examples, prefixed names included, and what they name.
#[test]
fn paths_of_the_profile_are_read() {
    let credential = json!({"credentialSubject": {
        "gx:legalAddress": {"gx:countrySubdivisionCode": "FR-HDF"},
        "driversLicense": {"driving_privileges": [
            {"vehicle_category_code": "B"}, {"vehicle_category_code": "C"}]},
        "odd.name": 1
    }});
    for (path, values) in [
        (
            "$.credentialSubject.gx:legalAddress.gx:countrySubdivisionCode",
            vec![json!("FR-HDF")],
        ),
        (
            "$.credentialSubject.driversLicense.driving_privileges.vehicle_category_code",
            vec![json!("B"), json!("C")],
        ),
        (
            "$.credentialSubject.driversLicense.driving_privileges[1].vehicle_category_code",
            vec![json!("C")],
        ),
        (
            "$.credentialSubject.driversLicense.driving_privileges[*].*",
            vec![json!("B"), json!("C")],
        ),
        ("$['credentialSubject']['odd.name']", vec![json!(1)]),
        ("$.credentialSubject.missing.code", vec![]),
    ] {
        let found = ClaimPath::parse(path).unwrap();
        let found: Vec<_> = found.select(&credential).into_iter().cloned().collect();
        assert_eq!(found, values, "{path}");
    }
}

/// What is not a plain path is refused instead of read as something else.
#[test]
fn other_expressions_are_refused() {
    for path in [
        "",
        "$",
        "credentialSubject.id",
        "$..id",
        "$.a[?(@.b == 1)]",
        "$.a[0",
        "$.a[]",
        "$.a['']",
        "$.a.",
    ] {
        assert!(ClaimPath::parse(path).is_err(), "{path}");
    }
}
