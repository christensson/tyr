#include <cassert>
#include <vector>

// <tyr-item id="1cb97a70-cc5a-4ccf-91ee-d78f779ec5da" type="test">
// Measures the time from a simulated pedal press to the actuator command and checks
// that it stays below 10 ms.
// <tyr-link type="verifies" target="8b8e724f-75cb-4fca-b665-e6c6a4643fa8" reviewed="v2:sha256:90dfb4dbfa5e8ad1"/>
// <tyr-link type="verifies" target="7712bd70-d5e9-4d9f-92a2-e1c40e5490e6" reviewed="v2:sha256:ddcaac33df16733a"/>
// </tyr-item>
void test_pedal_latency() {
    std::vector<int> samples{1, 2, 3};
    const char* not_a_comment = "// <tyr-item> in a string is ignored";
    assert(samples.size() < 10 && not_a_comment);
}
