# Example: a vehicle using part of a product

The wiper of a made-up van, the Vela 3, which uses part of the wiper platform in
[`../wiper-platform`](../wiper-platform): wiping and washing, with a heated nozzle and
without the rain sensor. [Product lines](../../docs/guide/product-lines.md) tells the
story.

- [`requirements/scope.md`](requirements/scope.md) holds `SCOPE-1`, an item of a
  `selection: true` type: one query per platform document, with the van's options, and
  the rows tyr wrote below them. That is the van's part of the platform.
- [`requirements/vehicle.md`](requirements/vehicle.md) holds the van's own requirements,
  each allocated to the platform requirements that meet it.
- The model takes the platform's event type, its event source and its field types
  (`uses:` and `from:`, read from the platform's model), so the platform's test results are
  judged through the platform's `verifies` links, with one rule of the van's own: what
  `SCOPE-1` does not select is out of scope.

```sh
tyr check --strict
tyr list --project wiper-platform -q 'selected("platform_scope")'      # the van's part
tyr list --project wiper-platform -q 'type == "prd_req" && !selected("platform_scope")'
tyr events ../wiper-platform/test-results/rig-base.log --strict        # bench 1: all selected pass
tyr events ../wiper-platform/test-results/rig-rain.log                 # bench 2: one not concluded; the heater out of scope (no heated nozzle)
```

Add a requirement to `../wiper-platform/requirements/wash.md` and `tyr check` reports
`SCOPE-1`'s table as out of date, `tyr events` warns `stale-selection` and expects the
new requirement at once; `tyr check --fix` writes the rows again. Link `VEH-1` to
`PRD-WIPE-3` (rain) and `tyr check` warns `link-outside-selection`.
