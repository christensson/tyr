# Software requirements: the web UI

The browser front end (`tyr webui`, `crates/tyr-web`, ADR 0020).

```xml tyr
<tyr-item id="5ded177a-0d27-44d4-8ba6-7502ce45ff48" type="sw-req" status="implemented">
```

### Start the web UI

`tyr webui [ITEM]` shall serve the project and its externals on loopback (`--port`, else `webui.port` in tyr-config.yml, else a free port), print a one-time login address and open it in the browser (`webui.browser`, else `TYR_BROWSER`, `BROWSER`, the system's) unless `--no-open`, on the item when one is given; `--readonly` and `--write-externals` as elsewhere. It shall write a discovery file readable by the user only, so that a second `tyr webui` for the same project opens the running server with a new login address instead of starting another. A build without the browser app shall serve a page that says how to build it.

```xml tyr
<tyr-field name="key">SW-WEB-1</tyr-field>
<tyr-link type="refines" target="8cf40616-a576-4942-a1fc-5f8ae5cc4a24"/>
</tyr-item>
```
