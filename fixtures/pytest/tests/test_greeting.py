import pytest

from greeting import greet


def test_greets_by_name(record_property):
    # A Python name cannot hold `<contract>::<criterion>`.
    record_property("rein-criterion", "greeting::AC-001")
    assert greet("Ada") == "Hello, Ada!"


def test_needs_a_name(record_property):
    record_property("rein-criterion", "greeting::AC-002")
    with pytest.raises(ValueError):
        greet("")


@pytest.mark.parametrize("name", ["Ada  Lovelace", "José"])
def test_keeps_the_name_as_it_is(name):
    assert name in greet(name)
