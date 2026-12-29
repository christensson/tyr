<tyr-item id="bbbbbbbb-0000-4000-8000-000000000001" type="platform_scope" key="SCOPE-ALPHA">
The vehicle uses what the product does with a heated nozzle.

<tyr-list>
<tyr-query project="product" q='type == "prd_req" && "heated_nozzle" in needs'/>
</tyr-list>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000012" type="veh_req" key="VEH-2">
The vehicle shall keep its windscreen clear.
<tyr-link type="answers" project="product" target="aaaaaaaa-0000-4000-8000-000000000003"/>
</tyr-item>

<tyr-item id="bbbbbbbb-0000-4000-8000-000000000013" type="veh_req" key="VEH-3">
The wiper shall start by itself in rain.
<tyr-link type="allocates" project="product" target="aaaaaaaa-0000-4000-8000-000000000002"/>
</tyr-item>
