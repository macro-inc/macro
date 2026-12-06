# Project templates

Project templates create task projects (`initiative`), never Drive folders.
The web entry points require `enable-project-templates`, enabled by default only
in development. The REST and SDK APIs use ordinary account authorization.

## Author and apply

The desktop and phone project composer share a template picker. Choosing a
template fills a fresh draft while retaining its launch context. Replacing edited
fields requires confirmation. New template and Edit open an independent authoring
session; cancelling leaves the project draft unchanged. Template ownership is
personal or team-owned and does not determine sharing of created projects.
Both template editors use a bare neutral layout icon and a wide name input with matched placeholder sizing, a 120-character limit, and a persistent neutral underline that accents on focus. The footer Share with team switch selects personal or team ownership for new templates and is disabled for existing templates; the created-project sharing default remains unchanged. Dirty Close, Cancel, Escape, and outside interaction ask before discarding; pristine editors close directly. Delete template sits with the header actions, as text on desktop and a trash button on phones. Cancel/Save remain together in the footer. Cached choices disappear immediately on deletion and are restored on failure.

Templates hold a default name, Markdown description, selected properties and
optional values, sharing, and up to 100 ordered starter tasks. Each starter holds
inline fields, an optional task-template reference, and an assignee selection:
fixed person, project lead, or unassigned. A starter's agent is its own `agent`
setting and the project's is an ordinary Agent default; neither is ever an
assignee. Templates saved before the Agent field are brought up to date when
read (listed, opened, or applied), and so are plans admitted before it when
they resume: agents in the project's Assignees default become its Agent default
(the first one; the field holds one) and a starter assigned to an agent takes
it as its own `agent` and is left unassigned. Writes that name an agent as an
assignee are still refused. The server resolves references when
creation begins. Missing or inaccessible references use inline fields; other
lookup failures stop creation. Starter-task editing, lists, and sections are currently hidden in the web UI; backend and SDK support remain available. Saving a template preserves existing hidden blueprints, and templates with no starter tasks work normally.

**Save project as template** in the project title menu captures the current
project and its open tasks. Existing dates become relative calendar-day rules.
Capture rejects more than 100 open tasks rather than truncating the list.

## Dates

Both task and project templates share the additive `dates` object:

```json
{
  "start": { "type": "relative", "days": 0 },
  "due": { "type": "fixed", "date": "2027-01-15" }
}
```

Each member is a fixed `YYYY-MM-DD` calendar label, a relative whole-day offset,
or `null` for no date. The editor uses one searchable flat list of relative rules and fixed dates, with the calculated calendar date beside each relative rule. Typing a number offers days, weeks, and a fixed day of the month; Custom date opens the calendar, and Clear date removes the value. Nonzero multiples of seven display as weeks; negative offsets read before the anchor. The phone sheet fills its available height and applies changes only on Done. New templates start at apply day (`0`) unless changed or cleared.
Start and due triggers stay together without duplicates and show only their values once set. Start rules use Immediately, Day after, or a short days/weeks-after phrase; due rules use Start + 2 weeks or Start + 3 days. Full rules remain in tooltips. The due trigger uses a flag icon distinct from the calendar start icon. Relative and fixed choices have explicit group headers, and Custom date/Clear date stay pinned below the scrolling list. Current values keep their checkmark; there is no separate Current row.

For project and ordinary task templates, relative start uses apply day, and
relative due uses draft start or apply day when start is unset. Starter-task
start and due both use the project's start, or apply day when the project has no
start. All arithmetic uses the applying user's IANA time zone and calendar days,
not elapsed 24-hour intervals. Direct composer edits detach only that draft date;
changing draft start recalculates a still-relative due date.

Omitting `dates` preserves legacy task-template date property defaults unchanged,
including absolute timestamp and time precision when a starter references the
legacy template. New tagged dates override those defaults, including clearing a
date. They remain additive in the REST, SDK, and generated MCP schemas.

## Persistence and recovery

`crates/project_templates` owns project validation, capture orchestration,
application planning, and PostgreSQL adapters. `crates/entity_templates` owns the
shared ownership/revision policy, calendar rules and arithmetic, and reusable
property configuration. Task-template references use `crates/task_templates`.

- `/project_templates` and `/project_templates/{id}` expose revision-guarded CRUD.
  Lists return up to 100 records in creation order; pass the last ID as `after`
  to continue. Personal and team branches use separate bounded index walks.
- `POST /project_templates/capture/{initiative_id}` accepts `{ "timeZone": "UTC" }`
  and returns a configuration through a view receipt and owning services.
- `POST /project_templates/apply` accepts template ID/revision, `creationId`,
  project input, `timeZone`, and explicit `clearedPropertyIds`.

Application stores an immutable plan before creating entities. It assigns stable
project/task IDs, serializes attempts for one creation ID, and records completed
IDs. A response contains `state`, `projectCreated`, `projectId`, `createdTaskIds`,
`completedTasks`, `totalTasks`, and `templateRevision`. `partial_failure` is retryable with the exact
same request and creation ID. Changed input with the same identity conflicts.
The web failed draft retains the exact request and locks its fields while recovery
is pending. Retry finishes the same project even if rollout is disabled or the
original template is deleted. Clear Draft explicitly starts a different project.
SDK retries can pass the returned `templateRevision` without fetching the template.
An existing project whose creation was not acknowledged is accepted only when its
requested initial values still match the stored values. Missing, edited, or
unreadable values leave the application partial rather than overwriting edits.
A separate, bounded guard pool preserves progress connections; ledger statements
have timeouts, and application leases do not expire during in-flight effects.

The initiative service creates the project and description. The documents domain
creates replay-safe tasks, preserves already-created edits, and sets the canonical
Project property rather than the unrelated Drive-folder `project_id`. Creator and
delegated-agent attribution come from the authenticated creation principal.

## Shared frontend pieces

`features/templates` owns picker presentation, identity controls, field capture,
configuration conversion, and date rules. Task and project composers retain
separate lifecycle controllers. Project source queries are account/team scoped;
service calls stay in query adapters rather than views.
The project picker fetches the first 100-template page when opened and requests
later pages with the backend `after` cursor as the list scrolls near its end.
Show more remains available when filtered rows do not fill the list. Failed next
pages keep loaded choices visible and retry the same cursor. Loaded choices stay disabled until property definitions are ready; the picker trigger remains usable.
Search filters only pages already loaded; it does not search all server templates.
A selected template absent from loaded pages is checked by ID before detaching
it, so a selection from a later page survives reopening the picker.

## Excluded from v1

Milestones/phases, starter dependencies, recurring projects, galleries/marketplace,
and documents in templates are not included. Starter dependencies await their
underlying dependency support.
