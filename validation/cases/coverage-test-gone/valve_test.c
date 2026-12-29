// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test">
// Its test is there.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
void test_opens(void) { open_valve(); }

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test">
// Gone, but another test covers it.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
int valves;

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test">
// Fault: the only test is gone.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
int main(void) { return 0; }
