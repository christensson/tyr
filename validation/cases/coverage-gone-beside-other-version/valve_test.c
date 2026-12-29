// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test">
// Fault: gone.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
int main(void) { return 0; }

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test">
// Gone, but another test is there.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
int valves;

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test">
// Its test is there.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
void test_closes(void) { close_valve(); }
