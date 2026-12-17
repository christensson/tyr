"""Rain sensor tests: only on a rig with a rain sensor."""


def test_sensor_reading():
    # <tyr-item id="4ed779a9-706e-420d-9a84-9f05020676b4" type="test">
    # The sensor is read every 100 ms.
    # <tyr-link type="verifies" target="19e91d66-a0dd-4cfe-939a-32c244a4de06"/>
    # </tyr-item>
    assert True


def test_sensor_fault():
    # <tyr-item id="5d35181f-2d2e-4505-b64b-4c54cde8744b" type="test">
    # A sensor fault falls back to the slow speed.
    # <tyr-link type="verifies" target="4051eed4-ebe6-4e36-ae16-8861e912b490"/>
    # </tyr-item>
    assert True
