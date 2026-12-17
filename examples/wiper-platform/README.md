# Example: a configurable wiper platform

A product specified once, with every option: the wiper and washer of a platform that
vehicles take part of. Its options are features (`rain`, `heated_nozzle`); a requirement,
or a whole document, `needs` some of them, and an unset `needs` means every
configuration. [`../wiper-vehicle`](../wiper-vehicle) is a vehicle that uses part of it;
[Product lines](../../docs/guide/product-lines.md) tells the story.

```sh
tyr check --strict
tyr list -q '"rain" in (needs + doc.needs)'          # what needs the rain sensor
tyr list -q '(needs + doc.needs).all(f, f in ["heated_nozzle"])'   # a configuration without it
tyr events test-results/rig-base.log                  # bench 1: no rain sensor
tyr events 'test-results/*.log' --strict              # both rigs together
```

The tests (`tests/test_*.py`) run on two rigs, each with some of the options, and each
run names its rig and features in its source:

```xml
<tyr-event-source type="rig-run" commit="5d2c8e1a" rig="bench-1" features="heated_nozzle"/>
```

One `out_of_scope` rule per option (`tyr-model.yaml`) puts the requirements a rig cannot
test out of that run's scope, with the reason: on bench 1 the three rain requirements are
`out of scope (a)`, and over both rigs every requirement passes. The commits are text
only: the example has no version control.
