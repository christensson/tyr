# Software requirements: model

`<tyr-item id="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72" type="sw-req" status="implemented">`

### Model discovery

tyr shall find the model by walking up from the current directory (or from `-C DIR`) to the first `tyr-model.yaml` or `.tyr-model.yaml`, treat its directory as the project root, and report an error when none or both are found.

`<tyr-field name="key">SW-MODEL-1</tyr-field>`

`<tyr-link type="refines" target="8d410291-9ddc-4162-81ee-253e15455d05"/>`

`</tyr-item>`

`<tyr-item id="0a68948b-f4c7-4631-8b42-6d8af300eff8" type="sw-req" status="implemented">`

### Model elements

The model shall define file types (with a built-in file type for every built-in format, which the model may override or extend, and new ones with a built-in or declared format), item types (allowed file types, path globs, template, fields) and link types (allowed source and target item types, direction, required incoming or outgoing links).

`<tyr-field name="key">SW-MODEL-2</tyr-field>`

`<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>`

`</tyr-item>`

`<tyr-item id="1d879d63-2d19-4476-a3d6-903c049c509f" type="sw-req" status="implemented">`

### Typed fields

Fields shall have one of the types string, int, float, bool, enum or pattern; int and float may have a range, enum lists its values and pattern is a regex the whole value must match. A field may be required and may be unique across the project.

`<tyr-field name="key">SW-MODEL-3</tyr-field>`

`<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>`

`</tyr-item>`

`<tyr-item id="d362e0fd-1fa4-4674-9b79-cce4851e5865" type="sw-req" status="implemented">`

### Invalid models rejected

tyr shall refuse a model with unknown keys, unknown references, invalid types, ranges or regexes, duplicate names or missing templates, and say what is wrong.

`<tyr-field name="key">SW-MODEL-4</tyr-field>`

`<tyr-link type="refines" target="7c68df1d-fe11-4310-8201-ef50f4e48e35"/>`

`</tyr-item>`

