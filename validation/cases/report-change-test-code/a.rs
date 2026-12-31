fn helper() -> i32 { 1 }

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test" key="T-3">
/// Lights.
/// </tyr-item>
#[test]
fn lights() {
    // The lamp needs power.
    lamp.on(); // now
    assert!(lamp.lit());
}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test" key="T-1">
/// Holds with more than 5000 N.
/// </tyr-item>
#[test]
fn holds() {
}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000014" type="test" key="T-4">
/// Beeps once.
/// </tyr-item>
#[test]
fn beeps() {
    horn.on();
}
