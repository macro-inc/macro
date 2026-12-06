# Task templates

Task templates store a name and typed task configuration. Personal templates are private to the authenticated account. Team templates are visible to current team members, including after the creator leaves. Team admins and the creator, while still a member, can manage team templates. Ownership cannot change after creation.

`crates/task_templates` owns task-template CRUD and persistence. Shared ownership,
revision guards, calendar arithmetic, and reusable field configuration live in
`crates/entity_templates`; the existing JSON and OpenAPI contracts stay unchanged.
Templates saved before the Agent field may hold agents in their Assignees
default; reads move the first one to an Agent default and keep only people in
Assignees, so the composer submits what the server accepts.

## Rollout

The web composer uses the PostHog flag `enable-task-templates`, enabled by default
in development. `VITE_ENABLE_TASK_TEMPLATES=true` or `false` overrides it locally;
other builds defer to PostHog. Until the flag resolves, template controls and
recovery stay inactive while ordinary task creation remains available. Turning
the flag off hides desktop and touch template controls, stops template actions,
and pauses template editing without discarding the task draft or template buffer.
Re-enabling resumes the buffer after the description editor and definitions are
ready. Create More does not reapply saved templates while disabled. Property
pinning remains available. REST and SDK authorization are unchanged; the flag
controls the web experience, not API access.

Deploy the DSS reader that accepts `dates` before releasing dated writers. Keep
web template authoring disabled during that rollout and do not publish SDK date
support until all DSS instances use the compatible reader. Once a dated
configuration is stored, rollback must retain that reader: older
`deny_unknown_fields` readers reject the stored key. Disabling writers alone does
not make older readers safe again.

## Composer

The secondary template selector opens a searchable desktop dropdown or the existing touch picker sheet. No template is the default. Search is followed by No template, saved templates grouped under Personal and the team name, and New template at the bottom. The trigger shows the selected template's name, or No template with the menu's blank-page icon when none is applied; a trailing check marks its row. Managers get a row edit action on hover or keyboard focus, always available on touch. Loaded template choices stay disabled until property definitions are ready without disabling the picker trigger.

Selecting a saved template replaces untouched template fields, default task title, and description. Switching away from edited fields or prefilled task text requires confirmation. Launch-context property presets remain intact. A changed-field accent dot appears on the trigger and selected row, without modifying the shared property pills. Managers get Reset and Update template at the bottom of the picker. Task sharing counts as a field: changing the footer switch sets the dot, Reset restores its applied value, and Update template saves it. These actions leave the task title and description intact; Update template retains their saved defaults.

New template and Edit open an independent dialog over the preserved task draft after the picker finishes closing. Its header contains a bare neutral layout icon and a wide name input with matched placeholder sizing and a persistent neutral underline that accents on focus. Names are limited to 120 characters; empty names keep Save disabled. Editing keeps ownership fixed, with no header sharing control, ownership menu, or editor avatars. The underlying task returns unchanged after cancellation. New template captures its title, fields, and description, but not attachments.

Edit starts from saved defaults and keeps ownership fixed. Attachments and Create More are hidden. The editor footer Share with team switch is the sole ownership control: off creates a personal template and on creates a team template. It is disabled for existing templates. The task-sharing default is captured from the original draft and remains independent of ownership; change it through the ordinary task composer and Update template. Applying a stored value sets the task switch; omitted or null values leave it alone. Without a team the switch stays hidden and the stored value is ignored. Close, Cancel, Escape, and outside interaction ask before discarding dirty template edits; pristine editors close directly. Confirmed cancellation restores the task draft and sharing without changing the global default. Save template saves no task, then returns with the saved fields applied. Existing task title, prose, and attachments remain intact; blank title or description takes the corresponding saved default. Source values remain contextual and are not captured as reusable defaults. Delete template sits with the header actions: a secondary text action on desktop and a trash button on phones. Cancel and Save stay together at the footer's right. Deletion confirms, removes the viewer-scoped cached choice immediately, and restores it if the request fails.

Create More retains the selection and starts each fresh task's fields and text from the saved template, not edits specific to the submitted task. A task-specific sharing override applies only to the submitted task; Create another restores the saved template's sharing default. If the template has no sharing default, the current switch remains unchanged. Task and template-editor sharing values also survive draft recovery. Launch-context property presets, including grouped-view values and explicit assignees, remain authoritative. Its task action reads Create another. Desktop places expansion immediately left of Close. Ordinary task creation keeps its desktop/touch layout; independent template dialogs place Cancel and Save together in the footer.

Durable task submissions are not recovery candidates while their mutation is idle or pending. This prevents the unconfirmed-draft warning from appearing below the header during Create More. Unconfirmed settled attempts remain recoverable, including after restarting the app.

Template saves retain their immutable creation request inside the separate editor
buffer. Task submissions have no template-save checkpoint; saving a template and
creating a task are independent operations.

## Fixed and relative dates

Date defaults use the shared flat searchable date list inside the existing property popover or filling touch sheet. Relative rules show their calculated dates on the right, and fixed choices show Fixed date. Typing a number offers days, weeks, and a fixed day of the current month. Custom date opens the calendar; Clear date removes the default. The phone sheet keeps picks tentative until Done. Nonzero multiples of seven display as weeks, negative offsets read before the anchor, and offsets remain stored as whole days. New template starts default to apply day (+0). Fixed dates store a `YYYY-MM-DD` calendar label.
The date triggers stay adjacent in one nonwrapping group without duplicate Start controls. Once set, they show only their value. Start rules read Immediately, Day after, 3 days after, or 1 week after; due rules read Start + 2 weeks or Start + 3 days. Full rules stay in tooltips. When used, Relative to start, and Fixed date group headers distinguish rules from calendar dates, with muted resolved examples. Each date menu names its target property; unset pills use the standard dimmed property placeholder. Custom date and Clear date stay pinned below scrolling options. A flag-shaped due icon differs from the calendar start icon.
Relative start dates count from the apply day, and relative due dates count from
the current draft start (or apply day when start is absent). Whole-day arithmetic
uses the applying device's time zone, including daylight-saving transitions.
A direct due edit detaches only that draft's due date. Saved template rules remain
unchanged. Task and template-editor draft recovery retain their own apply anchors
and active rules; resuming an editor after local midnight does not shift its dates.

The additive `dates` configuration has `start` and `due` values, each null,
`{ "type": "fixed", "date": "2026-12-01" }`, or
`{ "type": "relative", "days": 14 }`. Offsets are bounded to ±3660 days.
Configurations without `dates` continue to decode and apply their original
absolute property defaults as fixed values; no stored template is migrated.
The SDK accepts the same tagged values through `dates` and exposes `template.dates()`;
MCP derives its schema from those public SDK types.

## Markdown initialization

Task creation passes optional pinned property definition IDs through the owned
`MarkdownInitializationOptions` domain argument. Omitted pins keep implicit editor
defaults and let an empty document use the golden snapshot. An explicit empty
list is distinct: it initializes through Lexical and writes an empty pin list.
The outbound adapter maps domain options into the lexical client's options;
the HTTP request uses lexical-service's `initialPins` field and omits it when absent.
Authorization and task property policy remain in the documents domain service.

## REST contract

Creation accepts an optional client-generated `id`. Retrying the same creation ID and normalized input returns the existing template without another write. Changed content, ownership, or creator conflicts; team retries still require current membership. Persist the creation ID before sending template saves.

All routes require account authentication. JSON field names use camelCase. `GET /task_templates?teamId=<uuid>` returns a JSON array of the caller's personal templates and templates from the requested team. Without `teamId`, it returns only personal templates. A nonmember requesting a team gets 403. `GET /task_templates/{id}` reads one currently accessible template and returns 404 for inaccessible records.

`POST /task_templates` accepts `CreateTaskTemplateRequest`: `{ "teamId": uuid | null, "name": string, "configuration": TaskTemplateConfiguration }`. Omit `teamId` for a personal template. It returns a `TaskTemplate` with HTTP 201. `PUT /task_templates/{id}` accepts `UpdateTaskTemplateRequest`: `{ "revision": integer, "name": string, "configuration": TaskTemplateConfiguration }`. It replaces content without changing ownership and returns the updated `TaskTemplate`. `DELETE /task_templates/{id}?revision=<integer>` returns 204. A stale revision returns 409; missing or inaccessible templates return 404. Invalid content returns 400.

`TaskTemplateConfiguration` is `{ "title"?: string | null, "shareWithTeam"?: boolean | null, "propertyIds": uuid[], "defaults": PropertyDefault[], "descriptionMarkdown": string }`. `shareWithTeam` controls whether created tasks are shared with the current team; it is independent of template ownership, so personal templates can create shared tasks and team templates can create private tasks. `title` is an optional default task title, separate from the template name; omitted, null, or empty titles leave a fresh task untitled. Existing stored configurations need no migration. `defaults` is optional and defaults to an empty array. Each `PropertyDefault` is `{ "propertyId": uuid, "value": SetPropertyValue }`, using the existing tagged property-value union. A default must refer to a listed property. Repeated `propertyIds` are deduplicated. Repeated defaults, more than 64 properties or defaults, empty names, names over 120 characters, descriptions over 16 KiB, and configurations over 32 KiB are rejected.

PostgreSQL stores this atomic configuration as JSONB. The API and domain use
`TaskTemplateConfiguration` and the tagged `SetPropertyValue` enum; the SQLx
adapter decodes JSONB into that concrete type. JSONB does not enforce property
foreign keys or value compatibility with a property's current definition.

`TaskTemplate` returns `id`, `userId` (null for team), `teamId` (null for personal), `creatorId`, `name`, `configuration`, `revision`, `createdAt`, `updatedAt`, and `canManage`. `canManage` is computed from current primary-backed membership and role facts. Content never appears in tracing fields. A template's revision starts at 1 and increments on each update. Deletes do not retain tombstones; server-generated IDs do not support replaying a deleted create.

The database cascades personal templates on account deletion and team templates on team deletion. Creator attribution becomes null on account deletion, so shared content remains without retaining the deleted account's identifier.
