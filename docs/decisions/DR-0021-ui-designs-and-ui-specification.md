# DR-0021: Show UI designs in decision records, and make the UI specification a grounding document

| | |
|---|---|
| **Status** | Proposed |
| **Date proposed** | 2026-12-30 |
| **Approved by** | *Name and date, once approved* |
| **Requirements** | None |
| **Related** | [AGENTS.md](../../AGENTS.md), [TEMPLATE.md](TEMPLATE.md). Adds to the rules in [DR-0003](DR-0003-agents-md-as-single-rule-source.md) |

## Context

The developer asked for two changes to how work is done here:

1. A change that alters the UI must show its design in the decision record, before approval is asked for.
2. The UI specification must have the same standing as the requirements, architecture and verification plan.

Today a record can describe a UI change in words only, so the developer may approve something that looks different
from what they imagined. DR-0018 has pictures, but no rule asked for them.

The UI specification is already in the table of grounding documents in `AGENTS.md`. The rules below the table treat it
differently, though. They tell agents to update it when a change is approved, not to get its new text approved. The
record template leaves it out too.

## Decision

**1. Show every UI change.** The UI is what a user sees on the coaster's screen, its LEDs, the web page and in the
output of the command-line tool. A record that changes any of it needs a screenshot or wireframe of each screen or
state that changes. A text block is enough for the command-line tool. The template gets a "User interface" section for
this.

**2. Make the UI specification a full grounding document.** Work must follow it. The exact change to its text and
pictures is proposed, and approved by the developer, before it is made. It still describes the UI as it is now, so it
is updated in the same change as the code.

```mermaid
flowchart LR
    a{"Does the change alter<br/>what a user sees?"} -- yes --> b["Add pictures of the design,<br/>and the exact change to<br/>the UI specification"]
    a -- no --> c["Write 'None' under<br/>User interface"]
    b --> d["Ask for approval"]
    c --> d
```

The rules apply to records first proposed after this one is approved. Records already proposed or approved do not need
to be changed.

The output of `cargo xtask` is not covered, because only developers see it. A change to how the encoder or button
behaves needs a picture only if what is shown changes too. It still needs an approved change to the UI specification.

## Why this option

- It is what the developer asked for.
- The rules go in the places agents already read: the rules, the workflow, the template and the final checklist.
- A section in the template makes a missing picture easy to see.

## Alternatives considered

| Alternative | Benefits | Why it was not adopted |
|---|---|---|
| Do nothing | No extra work for each record | Designs are approved without being seen, and the UI specification can change without approval |
| Only add the rule to `AGENTS.md`, not the template | Smaller change | The template is what gets copied, so the rule would be easier to miss |
| Allow a description in words for small changes, such as wording | Quicker for small fixes | "Small" is a matter of opinion. DR-0018 was a small change in wording, and its pictures were useful |
| Check in CI that a record has a picture | Cannot be forgotten | A program cannot tell whether a change alters the UI, or whether the picture shows it |

## Consequences

- `AGENTS.md` and the record template change. No code, tests or stored data change.
- `README.md` and the other documents name the UI specification, but give no rule about approval, so they stay as they
  are.
- Records for UI changes take longer to write, because the design must be drawn first.
- Older records are not changed.

## Benefits

- The developer sees a design before agreeing to it.
- The UI specification cannot change without the developer knowing.

## Risks

| Risk | How likely, and how serious | What we will do about it |
|---|---|---|
| A wireframe differs from what the firmware can draw | Possible, minor | A picture that does not come from the screen code must say that it is a wireframe. The final checklist compares the result with the design |
| Images make the repository larger | Certain, minor | Pictures of the coaster's screen are very small files |
| An agent misses the rule | Possible, moderate | It is in four places, and the developer still reviews each record |

## Verification

No automated test, as these are instructions. The check is by reading:

- Search the repository for every place that lists the grounding documents or their approval rule, and check that each
  agrees.
- Check that the changed Mermaid diagram renders.

## Changes to grounding documents

None to the requirements, architecture, verification plan or UI specification. These are the exact changes to
`AGENTS.md` and the template, to be applied after approval.

````diff
diff --git a/AGENTS.md b/AGENTS.md
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -18,3 +18,3 @@ Read the parts that matter to your task before you change anything.
 
-- Work must follow the requirements, architecture and verification plan.
+- Work must follow the requirements, architecture, verification plan and UI specification.
 - If a task needs one of them to change, or they disagree with each other or with the code, **stop and ask**. Show the
@@ -22,4 +22,5 @@ Read the parts that matter to your task before you change anything.
   until then.
-- [docs/UI_SPECIFICATION.md](docs/UI_SPECIFICATION.md) describes existing behaviour. Update it in the same change when an
-  approved change alters that behaviour.
+- [docs/UI_SPECIFICATION.md](docs/UI_SPECIFICATION.md) describes existing behaviour. When a change alters that
+  behaviour, propose the new text and pictures with the decision record. Once approved, update the document in the
+  same change as the code.
 - `docs/TASK NOTES.md` is the developer's own list. Read it, but do not edit it unless asked.
@@ -35,3 +36,3 @@ flowchart TD
     d -- yes --> e
-    b -- no --> e["Write a decision record,<br/>status Proposed"]
+    b -- no --> e["Write a decision record,<br/>status Proposed, with a<br/>picture of any UI change"]
     e --> f{"Developer<br/>approves?"}
@@ -88,2 +89,10 @@ change can have a short record.
 - Add a diagram where it helps explain the idea.
+- **Show every UI change.** If the change alters what a user sees on the coaster's screen, its LEDs, the web page or
+  in the output of the command-line tool, the record must have a screenshot or wireframe of the proposed design
+  **before** you ask for approval. This includes bug fixes and changes to wording.
+  - Show each screen or state that changes, and how it looks now if it already exists.
+  - Screenshots of the coaster's screen must come from the real screen code, or say that they are wireframes.
+  - For LEDs, draw the ring with its colours, and describe any movement. For the command-line tool, a text block with
+    the exact output is enough.
+  - Keep the images in `docs/images/decisions/`, with names that start with the record's ID.
 
@@ -166,2 +175,3 @@ Dependencies already in use when this rule was added have not been reviewed.
 - [ ] Its decision record is approved, and the index is up to date
+- [ ] The record shows the design of any UI change, and the result matches it
 - [ ] Tests were seen to fail first, and now pass
diff --git a/docs/decisions/TEMPLATE.md b/docs/decisions/TEMPLATE.md
--- a/docs/decisions/TEMPLATE.md
+++ b/docs/decisions/TEMPLATE.md
@@ -20,2 +20,7 @@ The route taken, in one or two sentences. Then enough detail to build it.
 
+## User interface
+
+A screenshot or wireframe of each screen, LED pattern, web page or tool output that changes, now and after. Required
+before approval is asked for. "None" if users will see no difference.
+
 ## Why this option
@@ -51,2 +56,2 @@ The tests that will be written first, and the requirements they check.
 
-Exact changes to the requirements, architecture or verification plan, or "None".
+Exact changes to the requirements, architecture, verification plan or UI specification, or "None".
````
