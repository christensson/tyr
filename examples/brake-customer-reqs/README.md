# Example: customer requirements

The customer's requirements on a brake system, as a tyr project of its own with its own
model. The brake controller project in [`../brake`](../brake) lists this project under
`externals` and links its system requirements to the items here with `satisfies`.

```sh
tyr check          # this project on its own
cd ../brake
tyr projects       # the controller project and this one, found through `path:`
tyr trace SW-BRK-1 --up
```
