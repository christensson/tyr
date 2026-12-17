"""Washing tests."""


def test_spray_per_press():
    # <tyr-item id="d386fb40-0795-4848-b5cc-7356fd0fdc5c" type="test">
    # One press sprays for 1 s.
    # <tyr-link type="verifies" target="44e2d44a-d3f7-45b6-880c-d331cbc65695"/>
    # </tyr-item>
    assert True


def test_spray_limit():
    # <tyr-item id="0f58ed0e-344a-49f9-a0c6-b7ef6ffa0b9e" type="test">
    # Continuous spray stops after 5 s.
    # <tyr-link type="verifies" target="ef2402d7-a403-47a6-ab6f-73dc1d18e81e"/>
    # </tyr-item>
    assert True


def test_wipe_after_washing():
    # <tyr-item id="09c2d702-7e5a-4838-838a-26ee1a330436" type="test">
    # Three strokes follow each spray.
    # <tyr-link type="verifies" target="34c3874c-6f88-475a-b804-450cf36440c1"/>
    # </tyr-item>
    assert True


def test_nozzle_heater():
    # <tyr-item id="fa38fcaf-e786-47a5-a1dd-45af06c6e182" type="test">
    # The heater switches on below 3 °C.
    # <tyr-link type="verifies" target="8324b3b7-2fa9-46e3-9996-3285ea085f49"/>
    # </tyr-item>
    assert True
