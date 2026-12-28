# Decision records

One record for each change, approved by the developer before the change is made. [AGENTS.md](../../AGENTS.md) has the
rules, and [TEMPLATE.md](TEMPLATE.md) is the starting point for a new record.

## Index

Newest last. IDs always increase and are never reused.

| ID | Title | Status |
|---|---|---|
| - | *No records yet. The first is DR-0001.* | - |

## Status

```mermaid
stateDiagram-v2
    [*] --> Proposed
    Proposed --> Proposed: corrections
    Proposed --> Approved: developer approves
    Proposed --> Rejected: developer rejects
    Approved --> Superseded: a newer record replaces it
```

| Status | Meaning |
|---|---|
| Proposed | Waiting for the developer. Work on the change has not started |
| Approved | The developer agreed. The change can be made |
| Rejected | Not going ahead. Kept so that the reasons are not lost |
| Superseded | Replaced by a newer record, which it links to |
