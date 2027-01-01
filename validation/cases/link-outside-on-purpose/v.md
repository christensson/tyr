<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="order" key="ORDER-1">
The vehicle takes the heated nozzle, and a rain function of its own.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && "heated_nozzle" in needs'>

- [PRD-1: The wiper shall heat its nozzle below 3 °C.](product/p.md)

</tyr-query>
</tyr-list>
<tyr-link type="replaces" project="product" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000012" type="order" key="ORDER-2">
The vehicle takes no wash function.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && "heated_nozzle" in needs'>

- [PRD-1: The wiper shall heat its nozzle below 3 °C.](product/p.md)

</tyr-query>
</tyr-list>
<tyr-link type="allocates" project="product" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000013" type="order" key="ORDER-3">
The vehicle replaces what the product does not have, and what it has given up.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && "heated_nozzle" in needs'>

- [PRD-1: The wiper shall heat its nozzle below 3 °C.](product/p.md)

</tyr-query>
</tyr-list>
<tyr-link type="replaces" project="product" target="aaaaaaaa-0000-4000-8000-000000000009"/>
<tyr-link type="replaces" project="product" target="aaaaaaaa-0000-4000-8000-000000000004"/>
</tyr-item>
