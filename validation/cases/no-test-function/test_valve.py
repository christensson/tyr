import pytest


# <tyr-item id="aaaaaaaa-0000-4000-8000-000000000030" type="test">
# Above its test, a decorator and a comment between.
# <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000001"></tyr-link>
# </tyr-item>
@pytest.mark.parametrize(
    "side",
    ["left", "right"],
)
# Both sides.
def test_opens(side):
    pass


# <tyr-item id="aaaaaaaa-0000-4000-8000-000000000031" type="test">
# Fault: a blank line parts it from the test below.
# <tyr-link type="verifies" target="aaaaaaaa-0000-4000-8000-000000000002"></tyr-link>
# </tyr-item>

def test_closes():
    pass
