#include <vector>
// <tyr-item id="aaaaaaaa-0000-4000-8000-000000000002" type="req" key="R-2">
// Stop when std::vector<int> holds more than 3 values and a < b.
// </tyr-item>
template <typename T> bool less(T a, T b) { return a < b && b > a; }
