<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="order" key="ORDER-1">
The vehicle takes the heated nozzle and the rain function, and has a rain function of its own.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && ("heated_nozzle" in needs || "rain" in needs)'>

- [PRD-1: The wiper shall heat its nozzle below 3 °C.](product/p.md)
- [PRD-2: The wiper shall start when the rain sensor reports rain.](product/p.md)

</tyr-query>
</tyr-list>
<tyr-link type="replaces" project="product" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000012" type="order" key="ORDER-2">
Another vehicle takes the heated nozzle, and has a rain function of its own.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && "heated_nozzle" in needs'>

- [PRD-1: The wiper shall heat its nozzle below 3 °C.](product/p.md)

</tyr-query>
</tyr-list>
<tyr-link type="replaces" project="product" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>
