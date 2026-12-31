/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
/// Holds with more than 5000 N.
/// </tyr-item>
#[test]
fn holds() {
    let force = brake.hold();

    assert!(force > 5000);
}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test" key="T-2">
/// Releases.
/// </tyr-item>
#[test]
fn releases() {
    brake.release();
    assert_eq!(brake.force(), 0);
}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3">
/// Lights.
/// </tyr-item>
#[test]
fn lights() {
    lamp.on();
    assert!(lamp.lit());
}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000014" type="test" key="T-4">
/// Beeps.
/// </tyr-item>
#[test]
fn beeps() {
    horn.on();
    assert!(horn.loud());
}

fn helper() {}
