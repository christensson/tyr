# Software requirements: platforms

```xml tyr
<tyr-item id="31d12a9c-2409-44c7-90c2-3c47a4949c24" type="sw-req" status="implemented">
```

### Line endings

tyr shall read files with LF or CRLF line endings and keep a file's line endings when editing it.

```xml tyr
<tyr-field name="key">SW-PLAT-1</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="430f6f47-3f8e-48a5-a9b6-d01b99596632" type="sw-req" status="implemented">
```

### Portable paths

Paths that tyr prints, matches against globs and passes to queries shall be relative to the project root and use `/` on every platform.

```xml tyr
<tyr-field name="key">SW-PLAT-2</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="f0b2bfdd-bac5-47d3-9524-81c57b778bdf" type="sw-req" status="implemented">
```

### Configuration location per platform

`tyr-config.yml` shall be found at `$TYR_CONFIG` when set; else on Windows in `%APPDATA%\tyr\`; on macOS in `$XDG_CONFIG_HOME/tyr/` or `~/.config/tyr/` when the file exists there, else `~/Library/Application Support/tyr/`; on Linux, WSL and other Unix systems in `$XDG_CONFIG_HOME/tyr/`, else `~/.config/tyr/`. In WSL, a Windows editor (a program ending in `.exe`, or any with `editor.windows_paths: always`) shall get the file as a Windows path (`wslpath -w`), unless `windows_paths: never`.

```xml tyr
<tyr-field name="key">SW-PLAT-3</tyr-field>
<tyr-link type="refines" target="d3b1b04c-5c19-47d1-92fd-4309759e8c53"/>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```

```xml tyr
<tyr-item id="338105a8-f20c-4afb-9622-298371feacdc" type="sw-req" status="implemented">
```

### The same stack on every system

tyr shall run its commands on a thread with an 8 MB stack on every system, as Linux and macOS give a main thread and Windows does not (1 MB), and a debug build shall parse its command line and check a small project within a 512 KB stack, so that no system runs out of stack where another does not.

```xml tyr
<tyr-field name="key">SW-PLAT-4</tyr-field>
<tyr-link type="refines" target="109e6501-506e-4302-8bc1-c8d47aaefb21"/>
</tyr-item>
```
