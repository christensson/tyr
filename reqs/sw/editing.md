# Software requirements: editing

`<tyr-item id="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c" type="sw-req" status="implemented">`

### Create from template

`tyr create` shall render the item type's template (or a built-in one), wrap it with a new id, fields and links in the file's comment style, and append it to a file, insert it after another item, or print it.

`<tyr-field name="key">SW-CREATE-1</tyr-field>`

`<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>`

`</tyr-item>`

`<tyr-item id="af3051e2-63e0-491a-9aac-09e01caaa7e9" type="sw-req" status="implemented">`

### Create validation

`tyr create` shall refuse unknown types and fields, invalid or duplicate unique values, missing required fields, disallowed file types or paths, disallowed links, and files outside the project root.

`<tyr-field name="key">SW-CREATE-2</tyr-field>`

`<tyr-link type="refines" target="ccc039ea-499d-4a31-930f-4c00d32f008a"/>`

`</tyr-item>`

`<tyr-item id="c7ab9d72-972f-488a-b2bc-35b118410c74" type="sw-req" status="implemented">`

### Add links

`tyr link FROM [LINKTYPE] TO` shall write a link into FROM when the model allows it, inferring LINKTYPE when only one, or only one specific, link type fits, and do nothing if the link exists.

`<tyr-field name="key">SW-LINK-1</tyr-field>`

`<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>`

`</tyr-item>`

`<tyr-item id="579361a5-57f4-4b55-a326-fc811e5b84f5" type="sw-req" status="implemented">`

### Remove links

`tyr unlink` shall remove the matching links, together with the lines they occupied.

`<tyr-field name="key">SW-LINK-2</tyr-field>`

`<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>`

`</tyr-item>`

`<tyr-item id="bbba286c-3ee9-4ff2-85fb-03f160c1dc62" type="sw-req" status="implemented">`

### Careful edits

Every edit shall keep the file's line endings, indentation and comment markers, verify that the result parses back to the intended change, and replace the file atomically.

`<tyr-field name="key">SW-EDIT-1</tyr-field>`

`<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>`

`</tyr-item>`

`<tyr-item id="01465e13-d9c3-4287-9d8b-849f99aff2d4" type="sw-req" status="implemented">`

### Edits keep unknown attributes

Every edit tyr makes (creating items, adding and removing links, assigning ids, rewriting the tag style) shall keep attributes it does not know on the tags it does not remove, byte for byte, so that later versions and other tools can store data on tags (such as a review fingerprint on a link).

`<tyr-field name="key">SW-EDIT-2</tyr-field>`

`<tyr-link type="refines" target="d739c7d3-d42f-422d-ad67-923035ecc220"/>`

`</tyr-item>`

