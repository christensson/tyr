<tyr-item id="aaaaaaaa-0000-4000-8000-000000000031" type="scope" key="SCOPE-1">
What the orders ask for; its rows were written while ORD-1 was in force.

<tyr-table columns="key, title">
<tyr-query q='type == "req" && linked_from("allocates")'/>

| Key         | Title                                           |
| ----------- | ----------------------------------------------- |
| [R-1](r.md) | Allocated by an order that was withdrawn since. |
| [R-2](r.md) | Allocated by an order in force.                 |

</tyr-table>
</tyr-item>

<tyr-item id="aaaaaaaa-0000-4000-8000-000000000032" type="scope" key="SCOPE-2">
What ORD-2 asks for, whatever became of ORD-1.

<tyr-table columns="key, title">
<tyr-query q='type == "req" && reached_by("ORD-2")'/>

| Key         | Title                           |
| ----------- | ------------------------------- |
| [R-2](r.md) | Allocated by an order in force. |

</tyr-table>
</tyr-item>
