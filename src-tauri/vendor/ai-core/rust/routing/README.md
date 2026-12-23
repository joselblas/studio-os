# ai-core-routing

One sentence in, things to do out. Spanish and English. No model, no network, no database.

```rust
let actions = ai_core_routing::understand("crea una tarea para revisar los sprites en Marea mañana", today, &catalog);
// [CreateTask { title: "Revisar los sprites", project_id: Some("marea"), due: Some(tomorrow) }]
```

- `understand`: tasks, projects, clients, agenda, ideas, memory, status, stop, mode, changes to the piece on the table, and work for a specialist. A list or a chained order becomes several actions. What it does not recognise is `Ask`.
- `chat_order`: which models to try for an answer. Local first, then accounts the person allowed; never for client material.
- `parse_when`, `language`, `project_in`, `person_in`: the parts, if you need only one.

The host keeps the data, carries out each action, records it and offers to undo it.
