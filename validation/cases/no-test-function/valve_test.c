/* Tests of the valve. */

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000020" type="test">
// Fault: its test is gone, and main moved up.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
int main(void)
{
    return 0;
}

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000021" type="test">
// Above its test, a condition between.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000022" type="test">
// A second item of one test.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
#ifdef HAS_VALVE
static void
test_opens(void **state)
{
}
#endif

static void test_closes(void **state)
{
    // <tyr-item id="aaaaaaaa-0000-4000-8000-000000000023" type="test">
    // First in the body of its test.
    // <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
    // </tyr-item>
    close_valve();
}

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000024" type="note">
// A note asks for no test.
// </tyr-item>
static int valves;

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000025" type="test" obsolete="true">
// Retired.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
// </tyr-item>
static int opened;

// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000026" type="test">
// Fault: nothing follows its comment.
// <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
// </tyr-item>
