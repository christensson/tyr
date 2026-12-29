#if 0
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000011" type="test">
// Fault: its test is never compiled.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
void test_closes(void) { close_valve(); }
#else
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000012" type="test">
// In the other branch.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
void test_opens(void) { open_valve(); }
#endif

#ifdef HAS_VALVE
#if 1
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000013" type="test">
// Compiled for some.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
void test_opens_twice(void) { open_valve(); }
#endif
#endif

/*
#if 0
*/
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000014" type="test">
// Below a comment that shows a condition.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
void test_opens_slowly(void) { open_valve(); }
