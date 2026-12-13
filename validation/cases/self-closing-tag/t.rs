/// <tyr-item id="aaaaaaaa-0000-4000-8000-00000000000a" type="test">
/// Self-closing in a documentation comment.
/// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
/// </tyr-item>
fn a() {}

/// <tyr-item id="aaaaaaaa-0000-4000-8000-00000000000b" type="test">
/// Paired.
/// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
/// </tyr-item>
fn b() {}

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="test">
// A plain comment: self-closing is fine.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"/>
// </tyr-item>
