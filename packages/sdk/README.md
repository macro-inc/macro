Macro's SDK: a Typescript library for harnessing the power of Macro

**[Read the SDK documentation](https://sdk.macro.com)** — a quick start,
plain-English entity guide, and complete API reference, served by the SDK docs Worker.

- **`generated/`**: generated Typescript types and a HeyAPI client from Macro's
  OpenAPI specs.
- **`src/`**: a hand-written ergonomic SDK layer that provides an "orm"-y API.

The [SDK reference build](../sdk-docs/README.md) uses TypeDoc to generate linked
Markdown and HTML from these sources at build time; the HTML is served with the
included static docs Worker.

## Usage

### Getting started

To get started, make a Macro client

```ts
import { Macro } from '@macro-inc/sdk';

const macro = new Macro({ }); // uses MACRO_API_KEY env var
```

### Authenticating

Every request the SDK sends carries exactly one Macro credential. There are three kinds.

| Credential | Minted in | Prefix | Acts as |
| --- | --- | --- | --- |
| API key | Settings → API Keys | `mak_` | the user who minted it |
| Bot token | Settings → Bots | `mbot_` | the bot, optionally on behalf of a user |
| Bearer token | a signed-in session | none (JWT) | the signed-in user |

#### API key

The default for scripts and integrations. Put the key in `MACRO_API_KEY` and construct with no options.

```ts
import { Macro } from '@macro-inc/sdk';

const macro = new Macro({});
const me = await macro.users.me();
```

Or pass it in code. `token` accepts an API key or a bearer token. The SDK picks the header from the prefix.

```ts
const macro = new Macro({ token: process.env.MACRO_API_KEY });
```

The explicit form names the credential kind. Use it when the key is not from an env var, or when it predates the `mak_` prefix.

```ts
const macro = new Macro({
  auth: { type: 'user', apiKey: process.env.MACRO_API_KEY },
});
```

An API key always acts as the user who minted it. `requestedAs` is bot-only.

#### Agent accounts

An agent has its own account and seat. Invite one with
`(await macro.teams.current()).invite('agent@example.com', { agent: true })` from your own
key (an agent's program is refused), or sign up at https://macro.com/app/signup/agent. After signing in, the agent sees its API key once in the
web app and uses it like any other key. It can set up its profile with
`macro.me.update({ name, profilePicture: await macro.me.uploadProfilePicture(bytes, options) })`
and mint more keys with `macro.apiKeys.create(name)`.

Switch between earlier uploads with `macro.me.update({ profilePicture: macro.images.byId(savedId) })`,
and read pictures with `macro.me.profilePicture()`, `user.profilePicture()` or
`macro.users.profilePictures(users)`. Pictures set through Macro are a
`StaticImage`; legacy URL pictures are an `ExternalProfilePicture` (`{ url }`).
Setting a picture is throttled to once a second per user and uploads to 20 an
hour; both fail with 429 beyond that.

#### Account managers

An agent account can manage a person's account: either side asks in their DM, and
the other side approves. An agent account can't be managed.

```ts
// As the agent, ask to manage a person's account:
const grant = await macro.accountManagers.askToManage(person);
// Once the person approves, the grant is active. Act for them with your own
// API key plus the grant (no token is issued):
const asPerson = grant.asManaged();
```

An agent's program (ExecuteCode, a routine) can't ask, approve or accept: those return 403,
so an agent account uses its own API key. A person can ask instead, with
`macro.accountManagers.askToBeManagedBy(agent)`, and the agent approves with its own
client, using the grant id from the card in the DM: `macro.accountManagers.byId(id)`, or
the newest grant between it and the person, in any status:
`macro.accountManagers.between(person)`. Approval activates the grant at once.

`asManaged()` returns a client with the same options and API key that also sends
`x-macro-account-manager-grant: <grant id>`; it throws for bot auth or a bearer token.
Requests through it act as the managed account, limited to the grant's scopes and
never reaching its managers, API keys and other credentials, sign-in, or deleting the
account, until either side calls `grant.revoke()` or the managed account revokes it in
Settings → Account Managers (then they fail with 401). Revoking the agent's API key ends
its delegation too. A grant approved before delegation (status `approved`) is activated
with `grant.accept()`.

A grant reaches only its scopes: `mail_read`, `mail_send`, `documents`, `tasks`,
`channels`, `calendar` and `databases`. Ask for what the work needs with
`askToManage(person, { scopes })` (without them, everything but `mail_send`); asking
again while the request is pending changes its scopes. The person chooses the scopes
when approving and can change them later in Settings → Account Managers. A call
outside them answers 403 with the scope it needed in `x-macro-account-manager-scope`.

#### Bot token

```ts
const asBot = new Macro({ auth: { type: 'bot', token: process.env.MACRO_BOT_TOKEN } });
const asWolf = asBot.requestedAs('macro|wolf@macro.com');
```

Bot requests carry an access scope. `user` uses the requested-as user's access, and is the default when `requestedAs` is set. `team` uses the owning team's access, for team-owned bots, and is the default otherwise. Pass `auth: { type: 'bot', token, scope: ... }` to override.

#### Bearer token

A session token, for code running with a signed-in user. Sent as `Authorization: Bearer`. The function form refreshes it.

```ts
const macro = new Macro({ auth: { type: 'user', token: () => session.accessToken() } });
```

#### Which header goes out

The backend rejects a request carrying two credentials with `400 ambiguous credentials`. The SDK sets exactly one.

| You passed | Header sent |
| --- | --- |
| `apiKey: '…'` | `x-macro-user-api-key: …` |
| `token: 'mak_…'` or `MACRO_API_KEY=mak_…` | `x-macro-user-api-key: mak_…` |
| `token: '<jwt>'` or `MACRO_API_KEY=<jwt>` | `Authorization: Bearer <jwt>` |
| `token: 'mbot_…'` | throws. Use `auth: { type: 'bot', token }` or `MACRO_BOT_TOKEN`. |
| `type: 'bot'` | `x-macro-bot-token` plus `x-macro-bot-scope` |

### Accessing our API

Our SDK acts lets you easily access any Macro "resource":

```ts
const doc = macro.documents.byId('doc_123');
const name = await doc.name();
```

```ts
const owner = await doc.owner();
const email = await owner.email();
```

### Experimental APIs

Methods, classes, and types annotated with `@experimental <feature-flag-name>` in their JSDoc are gated behind that feature flag on Macro's backend.

APIs marked `@experimental` might not show up on the frontend or be generally available yet, can fail with `403`/`404` when the flag is off for your account, and may change or be removed before general availability. Use them with caution.

### Forms

Forms collect answers into a table. Respondents can read questions and submit
without permission to read the response database.

```ts
const form = await macro.forms.create({ name: 'Workshop registration' });
const table = await form.table();
const name = await table.addColumn({ name: 'Name', type: { type: 'text' } });
await form.replaceLayout([
  {
    kind: 'questions',
    title: 'About you',
    questions: [{ column: name, required: true }],
  },
]);
const [question] = await form.questions();
if (!question) throw new Error('The form has no questions');
const receipt = await form.submit([
  { question, value: { type: 'text', value: 'Ada' } },
]);
```

Pass `table` to `macro.forms.create` to ask about an existing table's columns.
`editResponse` replaces the caller's answers while the form is open;
`myResponse` reads only that caller's receipt. Editors use `responseSummary`,
and `tally` is available to viewers when the owner enables `tallyVisible`.
Use `sharePermissions` and `updateSharePermissions` for sharing grants, and
`update({ audience: 'public' })` to allow anonymous responses.

### Creating, mutating, and deleting

```ts
const doc = await macro.documents.create({
  name: 'Weekly update',
  markdown: '# Week 32\n\n- shipped the thing',
});

await doc.rename('Weekly update (final)');
await doc.setTeamShare(true);
await doc.delete(); // soft delete; doc.restore() brings it back
```

### Entity appearance

Markdown documents, snippets, initiatives (task projects), forms, databases,
and routines expose `appearance()` and `setAppearance()`. Appearance is shared
with other viewers and requires edit access to change.

```ts
await doc.setAppearance({
  icon: { kind: 'emoji', value: '🌱' },
  color: 'green',
});
const appearance = await doc.appearance();
await doc.setAppearance({}); // restore the default icon and color
```

Writes replace both overrides without changing content timestamps. Omit an
override to restore its default. Colors use the same twelve-color palette as
tags and only tint Macro icons; native emoji keep their own colors.

### Sharing permissions
Documents, projects, calls and chats change their link and channel sharing with
`updateSharePermissions`; omitted fields are left as they are. Any item a
channel message can carry (a document or task, project, database, form, call,
email thread, agent session, external chat or calendar event) is shared with a
channel's current members, as posting it there does, through `shareWithChannel`:

```ts
await project.updateSharePermissions({
  linkShareAccessLevel: 'view',
  channelSharePermissions: [{ channel, accessLevel: 'comment', operation: 'add' }],
});
await doc.shareWithChannel(channel);
await event.shareWithChannel(channel);
```

### Listing and searching

List/search methods that can page return a genreator that auto-paginates:
iterate with `for await`, and `break` early to stop fetching:

```ts
for await (const doc of macro.documents.recent()) {
  console.log(await doc.name());
}

for await (const hit of macro.documents.search('quarterly revenue')) {
  console.log(hit.webUrl());
}
```

You can request all with `Array.fromAsync(...)`:

```ts
const allDocs = await Array.fromAsync(macro.documents.recent());
```

### Properties and favorites

Most entities carry user-defined properties and can be favorited:

```ts
await doc.favorite();
await doc.setProperty(macro.properties.byId('prop_status'), {
  text: 'In review',
});
const props = await doc.properties();
```

### Task creation

Task creation leaves an omitted `shareWithTeam` to the backend: tasks default to
team sharing, or private when the calling session cannot share. Explicit `true`
still requests sharing and is subject to the backend's permission checks.

### Task templates

`macro.taskTemplates` manages personal and team templates. Selected fields can
stay blank or carry a default. An optional `title` is the default task title,
separate from the template's `name`; description Markdown fills a blank task body.
Read the default with `template.title()`. Omitted update fields stay unchanged;
pass `title: ''` to clear the default.

An optional `shareWithTeam` controls task sharing independently of the template's
own `team`; `false` is an explicit private-task default. Omission leaves the
composer switch unchanged. Read it with `template.shareWithTeam()` and update it
with `template.update({ shareWithTeam: false })`. Property-only updates retain it.
Without a current team the composer hides the switch and ignores the saved value.

`dates` accepts independent `start` and `due` defaults: `null` for no date,
`{ type: 'fixed', date: '2026-12-01' }` for a fixed calendar date, or
`{ type: 'relative', days: 14 }` for a whole-day offset. Start offsets use the
apply date; due offsets use the draft's start, falling back to the apply date.
The app resolves calendar days in the applying user's time zone and follows
start changes until the due date is edited directly. Read the tagged rules with
`template.dates()`. Unrelated updates preserve them. Legacy absolute property
defaults remain fixed when `dates` is absent; no stored values are migrated.
The generated MCP methods expose the same additive tagged union.

Pass a client-generated UUID as `idempotencyKey` and retain it with the same input
when retrying creation. The server returns the same template rather than creating
a duplicate; changed content or ownership conflicts.

```ts
const effort = macro.properties.definition('00000001-0000-0000-0000-000000000008');
// Persist this key and input before sending; retries reuse both unchanged.
const creation: Parameters<typeof macro.taskTemplates.create>[0] = {
  idempotencyKey: crypto.randomUUID(),
  name: 'Bug report',
  title: 'Investigate issue',
  shareWithTeam: false, // create private tasks even from a team-owned template
  dates: { start: { type: 'relative', days: 0 }, due: { type: 'relative', days: 14 } },
  team: await macro.teams.current(), // omit for a personal template
  properties: [{ property: effort, defaultValue: { type: 'number', value: 0 } }],
  descriptionMarkdown: '## Details\n\n- [ ] Describe the task',
};
const template = await macro.taskTemplates.create(creation);
// After an uncertain response: await macro.taskTemplates.create(creation).
const templates = await macro.taskTemplates.list({ team: await macro.teams.current() });
await template.update({ name: 'Detailed bug report' });
```

Current team members can use team templates; the creator and current team admins
can edit or delete them. Ownership cannot change. Updates and `template.delete()`
use the observed revision; after a conflict, read a fresh handle before retrying.
Template edits and deletion never change tasks already created from them.

### Project templates

`macro.projectTemplates` creates, lists, captures, and manages personal or team-owned
project templates. `capture(project, { timeZone })` reads reusable defaults and
ordered starter tasks from an existing initiative without saving a template.
Property, assignee, and referenced task-template values come back as handles.
A template's `team` controls ownership, not its `shareWithTeam` project default.
`title` is the default project name, separate from the template name.

Project and starter-task `dates` preserve independent tagged `start` and `due`
defaults: `{ type: 'fixed', date: '2026-12-01' }`,
`{ type: 'relative', days: 7 }`, or `null`. Unrelated updates keep saved rules.
Update and delete use the handle's observed revision; after a conflict, read a
fresh handle. Edits never change projects already created from the template.

```ts
const project = macro.initiatives.byId(existingProjectId);
const draft = await macro.projectTemplates.capture(project, { timeZone: 'UTC' });
const template = await macro.projectTemplates.create({
  name: 'Planning',
  idempotencyKey: crypto.randomUUID(), // reuse with the same input on retry
  ...draft,
});
const input = {
  creationId: crypto.randomUUID(), // reuse this with identical project fields on retry
  timeZone: 'UTC',
  project: { name: 'Next plan' },
};
const result = await template.apply(input);
// Even on partial_failure, result.project and result.createdTasks are handles.
// Retry with the admitted revision to finish missing starter tasks, even if the
// template changed or was deleted. Keep creationId and project fields identical.
const retry = await macro.projectTemplates.byId(template.id).apply({
  ...input,
  revision: result.templateRevision,
});
```

### Databases

Databases are collections of tables. Tables, columns, and views are parts of
a database, not entities of their own, so they come back as handles that
resolve through the database's schema.

SQL is available through `database.query(sql)` or
`macro.databases.query(sql, { database })`. The scoped database resolves
unqualified names; joins can reach any other database the caller can view.
Results contain discriminated cell values, typed source rows and table-version
handles. SQL can also write; a statement executes once without automatic retries.

```ts
const database = macro.databases.byId('database-id');
const result = await database.query('SELECT "Name" FROM "Guests"');
console.log(result.result?.rows);
await database.query(`UPDATE "Guests" SET "Status" = 'Going' WHERE "Name" = 'Sam'`, {
  baseVersions: result.readVersions,
});
```

`baseVersions` guards written tables atomically. Check `truncatedTables`:
nonempty means a read hit the row cap and aggregates may be partial. SQL schemas
are dynamic, so result cells use a generated tagged union rather than an inferred
TypeScript interface for each table. The HTTP route is `POST /databases/query`.
`database.read(sql)` and `macro.databases.read(sql)` run one `SELECT` through
`POST /databases/query/read`, which refuses any write or schema command, so a
credential held to reads (a routine's dry run, an artifact viewer) can query.

To show a live answer in a document, save the `SELECT` as a question. The
server refuses anything but one `SELECT` that compiles, and chart columns the
`SELECT` does not return (`POST /databases/queries`). `toBlock()` is the
`<m-db-query>` block to put in a document's Markdown; it re-runs for whoever
views it. `withView()` restyles the answer without saving a new question.
`macro.databases.saveQuery()` saves a question whose tables span databases.

```ts
const question = await database.saveQuery({
  sql: 'SELECT "Party", COUNT(*) AS invites FROM "Guests" GROUP BY "Party"',
  title: 'Invites per party',
  display: { mode: 'bar', chart: { x: 'Party', y: ['invites'] } },
});
await macro.documents.create({ name: 'Invites', markdown: question.toBlock() });
const pie = question.withView({ displayMode: 'pie' }).toBlock();
```

The SDK's schema methods write typed ops through one endpoint,
`POST /databases/{id}/ops`. The methods below each send a one-op batch: the
SDK mints the new table, column, and option ids (UUIDv7) itself and builds the
handle it returns from the op's result.

```ts
const database = await macro.databases.create({ name: 'Events' });
const guests = await database.createTable({ name: 'Guests' });
const email = await guests.addColumn({ name: 'Email', type: { type: 'text' } });

// A select column only accepts labels you give it, at creation or later.
const rsvp = await guests.addColumn({
  name: 'RSVP',
  type: { type: 'select', multi: false },
  options: ['Yes', 'No'],
  after: email,
});
await rsvp.addOptions(['Maybe']); // labels it already has are skipped

await guests.rename('Attendees');
await rsvp.rename('Response');

// A relation column holds rows of another table, named by handle.
const hosts = await database.createTable({ name: 'Hosts' });
await guests.addColumn({
  name: 'Host',
  type: { type: 'relation', table: hosts },
});

// See what each type change would do to the existing values first.
const casts = await rsvp.casts();
await rsvp.changeType({ to: { type: 'select', multi: true } });

// A type change converts every value or refuses, naming the misfits. To keep
// the original, add a column of the new type after it, filled with the values
// that convert ("Response (Text)" unless you pass a name).
await rsvp.convertIntoNewColumn({ to: { type: 'text' } });

// Tabs: a new database starts with a "Table 1". Reorder by naming every
// table once, or delete one; a database keeps at least one.
const tables = await database.tables();
await database.reorderTables(tables.toReversed());
await (await database.table('Table 1'))?.delete();
```

Changing a column's type, reordering columns, and deleting a column send the
table version last read as the batch's base version: if the table changed
since, the server refuses with a 409 and nothing is written.
`convertIntoNewColumn` is the exception to one op per call: it reads the
conversion (`POST …/columns/{c}/conversion`, which changes nothing), then sends
one batch that creates the column and fills it, at the version that read saw.

To do several things at once, send the ops yourself. They apply in order in
one transaction, later ops see what earlier ones did, and a refused op leaves
the whole batch unwritten. Each op names the resource it changes (a `table`,
`column`, `rows`, or `view`) and what `change` it makes; each result answers
with the same `kind` and what happened as its own `change`. Ids for new
tables, columns, options, and views are yours to mint, so a later op of the
batch can name them:

```ts
import { v7 as uuidv7 } from 'uuid';

const notes = uuidv7();
const results = await database.applyOps(
  [
    {
      kind: 'column',
      table: guests.id,
      column: notes,
      change: {
        kind: 'create',
        definition: { source: 'new', name: 'Notes', type: { type: 'text' } },
      },
    },
    {
      kind: 'rows',
      table: guests.id,
      change: {
        kind: 'insert',
        rows: [
          [
            { column: email.id, value: { type: 'text', value: 'ada@example.com' } },
            { column: notes, value: { type: 'text', value: 'Vegetarian' } },
          ],
        ],
      },
    },
  ],
  { baseVersions: [{ table: guests, version: await guests.version() }] },
);
// results[1] is { kind: 'rows', table, tableVersion, change: { kind: 'inserted', rows: [rowId] } }
```

A refusal throws `MacroOpRefusedError`, naming the op at fault (`op`, and
`row` / `column` when one is) and, when the batch minted an id that already
names something, that id as `taken` (`{ kind: 'table' | 'column' | 'option' |
'view', id }`). A retried batch whose first attempt committed refuses this way.

```ts
import { MacroOpRefusedError } from '@macro-inc/sdk';

try {
  await database.createTable({ name: 'Guests' });
} catch (error) {
  if (error instanceof MacroOpRefusedError) console.log(error.op, error.taken);
}
```

A table's views are handles too. A board view reads where its cards sit:

```ts
for (const view of await guests.views()) {
  const layout = await view.layout();
  if (layout.kind === 'board') console.log(await view.positions());
}
```

### Rich message helper

Use the `msg` tagged template to build rich message bodies for channel messages
or documents.

```ts
import { msg, here } from '@macro-inc/sdk';

const channel = macro.channels.byId('chan_1');
const user = macro.users.byId('user_1');
await channel.send(msg`Hey ${user}, take a look at ${doc}. cc ${here}`);
```

These will render as @mentions in the Macro UI.

Wrap an item in `card()` to show it as a card instead of a chip: an email
thread, a calendar event, a task, an agent session or a pull request
(`pullRequestCard(url)` when you have only its URL). A card is a block of its
own, between paragraphs. `dateChip(date, label)` is a day or time.

```ts
import { card, dateChip, msg } from '@macro-inc/sdk';

const thread = macro.email.byId('thread_1');
await channel.send(
  msg`Found it:${card(thread)}Reply by ${dateChip('2025-12-01', 'Mon, Dec 1')}?`,
);
```

An email thread or a pull request adds no entry to the message's mentions, so
posting one never shares the thread with the channel: people without access see
only that it is an email.

### Generating images

`macro.images.generate()` makes an image with Google's Nano Banana model, charged
to the acting user's AI allowance, and stores it as a static file. Attach it to a
message with `images`; its width and height let the message reserve space before
the image loads. `image.toMarkdown()` is the `<m-image>` tag that shows it inline
in Markdown, such as an agent's reply; a static image is not a document, so never
mention its id as one. Pass up to three image documents or earlier images as
`referenceImages` to edit or combine them. `examples/generate-image.ts` runs this
end to end.

```ts
const image = await macro.images.generate({
  prompt: 'A watercolor lighthouse at dusk',
  aspectRatio: 'widescreen',
});
await channel.send('Fresh off the press', { images: [image] });

const night = await macro.images.generate({
  prompt: 'The lighthouse in image 1, at night under stars',
  referenceImages: [image],
});
```

### Posting to a channel webhook

The web UI can hand you a webhook URL and token for a channel. That token is a
bot token, so it goes in the normal place:

```ts
const macro = new Macro({
  auth: { type: 'bot', token: process.env.MACRO_WEBHOOK_TOKEN },
});

await macro.channels
  .byId(channelId)
  .send(msg`Deploy ${sha} finished. ${here}`);
```

Pass `{ silent: true }` to `send` or `reply` for a routine update that should
notify nobody, mentioned people included; the message still appears in the
channel. It works with every credential.

### Routines

Create scheduled or event-triggered routines through `macro.routines`. A
routine runs `steps` in order: an `agent` ("Ask AI") step hands the run to a
model or agent, and `code` steps run TypeScript against this SDK as the owner,
type-checked when saved. Routine configuration takes typed agent and event
resource handles:

```ts
const routine = await macro.routines.create({
  name: 'Daily summary',
  trigger: { type: 'cron', schedule: '0 0 9 * * *', timezone: 'America/New_York' },
  steps: [
    {
      type: 'agent',
      instructions: 'Summarize my open tasks.',
      model: 'anthropic/claude-sonnet-5-5',
    },
  ],
});
await routine.setEnabled(false);
const transcript = await routine.execute(); // Chat or AgentSession, if available
const executions = await routine.history(); // Each retains its parent routine
```

A cron `schedule` has 6 fields (second minute hour day-of-month month
day-of-week) or 7 with a year. The older single agent task (`prompt` and
`userPrompt`, with `model`, `agent` or both, instead of `steps`) still saves
and runs as one Ask AI step. Code steps' writes are attributed to Macro's
agent acting for the owner; set `dangerouslyOperateAsUser: true` only when the
user explicitly asks for the routine to act, send or post as them:

```ts
await macro.routines.create({
  name: 'Say hello',
  trigger: { type: 'once', at: '2027-11-03T14:30:00Z' },
  steps: [
    {
      type: 'code',
      title: 'Post hello',
      source: `export async function main({ macro }: StepContext) {
  await macro.channels.byId(channelId).send('Hello');
}`,
    },
  ],
  dangerouslyOperateAsUser: true,
});
```

Event triggers use `{ type: 'events', filters: [{ events, entities, condition }] }`;
`entities` takes typed references such as `{ type: 'document', entity: doc }`.
A filter on `email.message_received` or `email.labeled` alone can take `inboxes`,
`Link` handles from `macro.email.links()`, to watch only those of the owner's
inboxes; without it, it watches every inbox the owner reads. `routine.trigger()`
returns picked inboxes as `Link` handles too. `email.labeled` runs when a thread
gains one of the owner's Gmail labels or Outlook categories, as mail arrives or
later; its filter can take `labels`, `Label` handles from `macro.email.labels()`,
to run only on those. Labels an agent or another routine adds start it too,
but not a routine's own labels, an agent's labels in the owner's own mail, Gmail's
system labels and categories (Inbox, Unread, Important, …), drafts, mail that
arrives in spam or trash, or historical imports.
Saving it needs the owner's `enable-email-labeled-trigger` PostHog flag on top
of the `enable-event-routines` every event trigger needs; without it the save
fails with a 400 (`email label triggers are not enabled`).
Use `{ type: 'multiple', triggers: [...] }` to combine schedules and events.
`routine.update(options)` replaces task and trigger settings; `delete()` removes it.
Routines run as their owner, so share one as a template instead:
`routine.shareAsTemplate({ description, variables })` publishes a snapshot,
`routine.template()` reads it (undefined when not shared), and
`routine.activateTemplate(options)` creates the caller's own routine from it.
`routine.sourceTemplate()` returns the routine a template came from.
`template()` returns `undefined` when the routine isn't shared.

A GitHub trigger takes a filter of its own, with optional exact payload tests in
`match`. It needs the owner to have connected GitHub:

```ts
await routine.update({
  ...options,
  trigger: {
    type: 'events',
    filters: [
      {
        events: ['github'],
        github: { events: ['workflow_run'], actions: ['completed'], repositories: ['macro-inc/macro'] },
        match: [
          { path: ['workflow_run', 'name'], equals: 'CI' },
          { path: ['workflow_run', 'conclusion'], in: ['failure', 'timed_out'] },
        ],
      },
    ],
  },
});
```

### Agents, conversations and hosts

`macro.agents.list/create/byId` manage agent configuration; listed agents read
their runtime, coding/chat choice, apps, channel scope and permission settings.
`agent.update(patch)` changes only the settings it names (`PATCH /agents/{id}`);
`agent.replace(options)` replaces everything, including the owning team, and
`AgentOptions` takes channel, team and host handles. `macro.agents.coding()` lists the coding personas the caller can
start right now, built-in ones such as Cursor included; pass an entry's `agent`
to `macro.agentSessions.createManaged`.
`channel.agentConversations()` returns conversations with session and turn handles;
`conversation.startFresh(session)` and `turn.retry(actionId)` expose explicit
conversation controls. `session.toolApprovalById(id).answer(answer)` answers a
permission request scoped to that session.

`macro.harnesses.list/me/byId` manages agent hosts. `createPairing(options)` returns
separate pairing and device handles plus a device secret. Approve through
`pairing.approve(...)`, then `device.claim(deviceSecret)`; a pending claim returns
`undefined`. Host tokens and device secrets are never stored in entity handles.
Self-host operations (`me`, `agents`, `sessions`, `deleteSelf`) require the backend's
host authentication; ordinary user or bot credentials do not grant those rights.

### Drafts, filters and follow-ups

```ts
const inbox = (await macro.email.links())[0];
const draft = await macro.email.createDraft({
  subject: 'Follow-up',
  to: [{ email: 'ada@example.com' }],
  bodyHtml: '<p>Thanks for meeting.</p>',
}, inbox);
await draft.update({ subject: 'Follow-up notes', bodyMarkdown: 'Thanks for **meeting**.' });
const upload = await draft.addAttachment({ fileName: 'notes.txt', sha, size });
// Upload bytes to upload.uploadUrl, then verify before sending:
await upload.attachment.complete();
await draft.schedule('2026-11-01T09:00:00Z');
await draft.unschedule();
```

HTML input is UTF-8 encoded for the wire contract. The server renders `bodyMarkdown`
to HTML and plain text when it saves the draft, as `sendConfirmed` renders its body;
`bodyText` is sent verbatim. Draft writes retain the draft's
inbox selection, including delegated inboxes. `update` replaces content; omitted
recipients and body fields follow the server's replacement semantics.
`draft.forwardAttachment(attachment)` returns a draft-scoped attachment handle.
Use its `remove()` method to detach it. `email.scheduled({ inbox, pageSize })`
automatically pages; breaking iteration stops further requests.

`email.filters(inbox)` and `email.upsertFilter(options, inbox)` return filter handles
with `setImportant` and `delete`. Omit the inbox to select the caller's primary.
`email.contacts()` returns the service's address/interaction buckets.
`thread.calendarInvitations()` reads resolved invitations. `thread.followup()` and
`thread.setFollowup(command)` expose revision-aware reminder state; commands require
caller-persisted operation IDs. `email.reminders({ inboxes })` auto-paginates and
returns thread handles alongside reminder snapshots.

### Read receipts

`thread.readReceipts()` returns open totals for tracked sent messages.
`thread.readReceiptEvents(message, { maxItems })` iterates detailed opens,
newest first. Each open carries a message handle, `openedAt`, a coarse device,
its source, and `readerName` when a person opened their received copy in Macro.
Automatic image loads do not prove someone read the email.

`macro.email.recentReadReceipts({ inboxes, maxItems })` iterates the newest
recorded open per thread in owned or delegated sending inboxes, with thread,
message and inbox handles. Omit `inboxes` for all accessible inboxes; pass an
empty array for none. Older aggregate totals may have no detailed history.

Thread totals and history require current ownership, direct sharing or team
access on every read. A public link never grants receipt access. The SDK does
not record opens: that signal requires a person's own session in the app.

### Saved views

```ts
const view = await macro.savedViews.create({
  name: 'Invoices',
  config: {
    kind: 'email',
    version: 1,
    filters: {
      inboxIds: [], participants: [{ type: 'domain', domain: 'example.com' }],
      participantFields: ['from'], subject: ['invoice'], starred: false,
      attachments: [], calendarInvite: false, tags: [],
    },
  },
});
await view.edit({ name: 'Bills', team: macro.teams.byId(teamId) });
for await (const each of macro.savedViews.list({ kind: 'email' })) {
  console.log(await each.name());
}
await macro.savedViews.reorder('email', [view]);
await view.remove();
```

A saved view is a named filter definition the app shows in a surface's sidebar
(`kind` picks the surface, such as Email). `edit` and `remove` are checked
against the revision the handle last saw: a write made elsewhere since then
fails with a 409 conflict instead of being overwritten, and `view.refresh()`
picks up the current revision. Order is personal; `reorder` sets yours for one
kind.

### CRM email contribution

`macro.crm.emailPrivacy` manages only the authenticated member's contribution,
including when their CRM viewing permission is off. `get()` is read-only and
returns the current mode, selectors, mailbox handle and observed-state token.
`settings()` reads domain exclusions; `excludedThreads()` lazily lists private
thread exceptions. Existing team-wide domain methods remain on `macro.crm`;
`emailPrivacy.blockDomain` and `unblockDomain` edit personal exclusions.

Rules use `{ schemaVersion: 1, include: [...] }`. Selectors are `thread` with an
`EmailThread`, `contact` with a `Contact`, `company` with a `Company`, or
`address` / `domain` with the corresponding string. A participant match includes
the whole thread, across eligible past and future mail. Contact/company rules
follow live records. Private-thread, domain and personal-email exclusions always
win. Narrowing or withdrawal leaves CRM records in place; a teammate's eligible
copy remains independent.

```ts
const privacy = macro.crm.emailPrivacy;
const state = await privacy.get();
if (!state.authoringAvailable || !state.token) {
  throw new Error('Selective contribution is unavailable.');
}
const checked = await privacy.validateRules({
  schemaVersion: 1,
  include: [{ kind: 'domain', domain: 'example.com' }],
});
const idempotencyKey = crypto.randomUUID();
const result = await privacy.replaceRules(checked.rules, {
  ifPolicy: state.token,
  idempotencyKey,
});
```

`replaceRules` directly activates the replacement; member-authorized agents need
no separate human confirmation. `enableAll` and `withdraw` take the same options.
Keep the exact token, key and command for retries. A 409 requires fresh inspection
and a new decision; the SDK never refreshes or retries automatically. A result
with `replayed: true` describes the original commit, not current sharing. Server
rollout and credential restrictions remain authoritative.

Optional counts use `preview()` to inspect the current slot, then
`previewRules(rules, { ifPolicy: state.token, ifPreview: previousPreview })`.
A preview handle's `get()` refreshes only that preview and `cancel()` names that
exact identity. Superseded handles cannot read or cancel newer work. Only
`status: 'complete'` means exact counts; running/partial counts are lower bounds,
and stale/cancelled results are not current estimates. Counts are mailbox-local,
limited to 10,000 scanned raw threads and five minutes. Previewing does not grant
contribution or schedule mail backfill.

`history()` iterates owner-only audit events in pages of fifty. Revision handles
on current state, mutation outcomes and history read immutable definitions with
`get()`; they never fetch target content or reapply rules. Verified agent/session
provenance is read from history, never supplied by the caller.

Legacy members without a policy token retain `setConsent(false)` for withdrawal.
`setConsent(true, inbox)` uses the existing all-mail opt-in, bound to the chosen
primary inbox; members with a policy token use `enableAll` / `withdraw` instead.
`setThreadExcluded(thread, excluded)` reuses the existing thread-exclusion API and
its rollout gate. The SDK changes no flags and adds no settings UI.

### CRM member access

`macro.crm.access()` reads the caller's current team and effective CRM access,
even when access is denied. `team.members()` includes `crmAccess` for each member.
Admins and owners use `team.setMemberCrmAccess(user, enabled)` to deny or restore
an ordinary member; admins and owners cannot be denied. This never changes the
member's mailbox contribution consent. The mutation returns 503 until the
server rollout enables access changes; existing denials remain enforced while
changes are disabled. Record, search, email and tool requests
recheck access on the server. A separately shared pipeline still exposes its own
rows and cell values, while its CRM record references need separate access.

### CRM contact fields

A contact holds several addresses, one of them primary: `contact.emails()` lists
them, primary first. `addEmail(address)` adds one, `setEmail(address)` makes one
the primary (adding it when the contact does not hold it), and
`removeEmail(address)` removes one; removing the primary promotes the oldest
address left. Removing an address deletes nothing else: the contact stops
showing that address's mail. An identical retry of any of them is safe.

`setCompany(company)` links or switches a contact with a personal-provider
primary to a Company handle in the same team, and `unlinkCompany()` removes the
link. A contact with an address on one of its company's domains
(`contact.companyDomain()`) can do neither, and the last of those addresses
(`contact.companyDomainEmails()`) cannot be removed. All of them preserve
identity and reject same-team email conflicts without merging records.

### CRM pipelines and initiatives

`macro.crm.pipelines.create/list/byId` returns pipeline handles. Rename, sharing,
permissions and trash operations live on the pipeline. `pipeline.table()` returns
its table handle, with column and row handles. `rows()` and `queryRows({ rows, query })`
fetch through the pipeline's authorization boundary and auto-paginate.
`(await pipeline.table()).views()` returns scoped `PipelineView` handles;
`view.detail()` reads its definition and `view.positions()` reads its saved board
order through pipeline permissions.
`pipeline.applyOps(ops, { baseVersions: [{ table, version }] })` accepts the generated
atomic database operation contract, including batch-local UUIDs, like
`Database.applyOps`. Table and column reads share a schema cache invalidated by
successful batches. Call `row.refresh()` to reload a row after a batch changes it.

A pipeline that tracks companies or contacts has an **Outcome** field (`Open`,
`Won`, `Lost` or `Declined`, a deal the team turned down, independent of Stage) and a currency field beside each
monetary field, such as `Revenue currency`; new entries default to `Open` and
`USD`, and neither field can be emptied. `listWithFields()` and `find()` name
each monetary field's `currencyField`, `find()` returns one total per
`currency` for it, never converted or combined, and an update's changes carry
`beforeCurrency` and `afterCurrency` for a monetary field.

`macro.initiatives.create/byId` groups tasks and members. Relations return user
and task handles; `initiative.update({ name, members, sharePermission })` and
`delete()` manage it. `initiatives.list({ query, status, priority, assignee,
dueAfter, dueBefore, sort })` iterates the matching initiatives with their Status,
Priority, assignees, due date and progress over the tasks the caller can view;
`initiatives.summaries()` reads every name in one request.
`initiative.properties()`, `setProperty()` and `deleteProperty()` read and set
its Status, Priority, Assignees, dates, Companies, Contacts and custom
properties as on a task; initiatives can't be favorited.
`initiative.description()` returns its description as Markdown, and
`comments()`, `comment(body)` and `commentById(id)` read and write its
discussion; `comment.reply(body)` answers a thread. Its comments are the same
`DiscussionComment` handles CRM companies and contacts use (formerly
`CrmComment`).

Pass `{ silent: true }` to `comment` or `reply` on a task, document,
initiative, company or contact for bookkeeping that should notify nobody:
owners, assignees, thread participants and mentioned people get no push, email
or inbox entry, and the comment still appears in the discussion. A mentioned
person still gets the access a mention grants on a link-shared document.

### Access requests and message threads

Documents, chats, projects, initiatives, databases, calls, email threads and agent
sessions expose `.access`. `access.state()` returns review rights, typed requests,
and an optional continuation offset. `submit(level)`, `cancel(revision)`,
`request.resolve(level)`, `direct()`, `grant(user, level)`, and `remove(user)` use
server authorization and optimistic request revisions. Omit the level on
`request.resolve()` to decline. Resolved request handles retain their result even
after they leave the pending listing.

New sharing updates use `SharePermissionOptions`: channel grants name a channel
handle, operation (`add`, `replace`, `remove`) and optional access level.

Channels, documents, CRM companies/contacts and calls expose
`messageThreadById(id)` for thread resolution, anchor detachment and deletion.
`timelinePage({ messages, around, cursor, limit })` returns a mixed timeline with
seeded message handles and typed activity actors. Selectors must belong to the same
parent. Cursors are opaque; pass the returned cursor on the next request.
`channel.recordActivity(type)` records a view or interaction; `channels.activity()`
reads activity handles. `ChannelPicture.byId(uploadId)` references an uploaded
picture for `channel.setPicture(picture)`; omit it to clear the picture.

### Meetings and calendar browsing

`macro.meetings.create/list/active/lookup` returns meeting handles. `list()` contains
the caller's newest 100 standalone meetings; use `lookup(invitationToken)` for
channel meetings and other invitations. A seeded meeting retains its lookup token
when mutations invalidate metadata. `update`, `cancel`, `invite(email)`,
`inviteUsers(users)`, `invitePermissions` and `webUrl` live on the meeting.
`call.meeting()` creates or reads its shareable meeting; calls also expose
`editTranscript(assignments)` and `toggleTeamShare()`.

### Programmatic calls

Use `macro.calls.active()` to find joinable live calls and reconcile missed
`call.*` events. `macro.calls.summaries(calls)` previews live or archived call
handles in one request. `channel.activeCall()` checks without starting a call; use
`channel.startCall()` only when intending to ring channel members. A live
`call.join()` never creates a replacement call. `meeting.join()` enters with
an account and `meeting.joinAsGuest(name)` uses the invitation link.

Each entry returns a `CallConnection` with the LiveKit URL, token, identity,
room name, call handle, and `started` flag. Pass the token directly to a
LiveKit client; it is omitted from JSON and console inspection. Call
`connection.leave()` when finished. Joins default to `onOtherCall: 'fail'`;
pass `{ onOtherCall: 'switch' }` to move intentionally, or `{ replace: true }`
to take over an existing connection for the same identity. Branch on
`InOtherCallError`, `AlreadyConnectedError`, and `CallEndedError`.

`call.ringState()` reads this account's ring state, `call.participants()` reads
the live roster with user handles, `call.decline()` declines its ring,
`call.discussion()` returns the call chat or its channel thread, and
`call.recording.bytes()` downloads through the Macro host. Historical
participants remain available as `call.historicParticipants()`.


`calendar.occurrences(viewport)` auto-paginates and seeds event handles.
`calendar.teamPage(viewport)` includes the roster and an optional next cursor;
`teamOutOfOffice(viewport)` reports `hasMore` when its bounded results are truncated.
`availabilityCalendars`, `calendar.setContributesToAvailability`, `teamSharing` and
`setTeamSharing` manage availability and sharing preferences.

### Editing documents and tasks

`document.edit(instructions, options)` edits a markdown document or a task's body
by natural-language instructions. The AI editor merges its changes with anyone
editing at the same time. Say where (name the section or quote the text) and
describe the outcome:

```ts
const { revision, webUrl } = await document.edit(
  'Rewrite the "Summary" section as three bullet points. Keep the heading.',
  { fast: true },
);
```

It returns the new revision, not a diff; read `content()` to see what changed.
`options.signal` cancels the edit, keeping what was applied before the abort. A
refused edit throws `DocumentEditRefusedError` with the editor's reason;
`EditOutcomeUnknownError` means read the document before retrying.

### Canvases

`document.canvas()` reads and edits a native canvas's live, shared scene:

```ts
const canvas = document.canvas();
const scene = await canvas.scene(); // stable item ids, geometry, text, revision
await canvas.apply(
  "editor.move(['box'], 0, 40); editor.text('box', snippets.label)",
  { expectedRevision: scene.revision, snippets: { label: 'Shipped' } },
);
await canvas.edit('Arrange the boxes left to right as a flowchart.');
const image = await canvas.render({ items: ['box'] }); // a StaticImage
```

`apply` runs CanvasEditor code without a model and commits the batch whole or
not at all: `CanvasRevisionConflictError` (the scene changed since
`expectedRevision`) and `CanvasEditRejectedError` (the code failed) mean nothing
changed; `EditOutcomeUnknownError` means read the scene before retrying. `edit`
takes natural-language instructions, like `document.edit`, and is billed as an
AI edit. `render` keeps the PNG as a static file you own, ready to attach to a
message. A canvas links to `canvas.webUrl()` (`/app/canvas/<id>`).

### Spreadsheets

`documents.createSpreadsheet({ name })` creates a blank native spreadsheet, and
`documents.spreadsheet(document)` addresses an existing one. `read()` returns
every sheet's summary and the cells of the requested ranges with the revision,
`calculate(formulas, { overrides })` evaluates scratch formulas without saving,
and `applyEdits(operations, { expectedRevision })` saves one atomic batch:

```ts
const sheet = macro.documents.spreadsheet(document);
const { revision, sheets } = await sheet.read({ ranges: ['A1:D20'] });
await sheet.applyEdits(
  [{ type: 'set_cells', sheetId: sheets[0].id, cells: [{ address: 'D21', value: '=SUM(D2:D20)' }] }],
  { expectedRevision: revision },
);
```

A workbook that changed since the read throws `RevisionConflictError` and
saves nothing: read again and rebuild the batch.

`sheet.edit(instructions)` hands the change to an AI writer instead, which reads
what it needs and saves one batch the same way. It is billed as an AI edit and
throws `DocumentEditRefusedError` with the writer's reason when it can't do it.

### Document lifecycle and other resources

`documents.createUpload(options)` reserves a binary document and returns upload
instructions. `document.prepareSave(parts)`, `save(options)` and `simpleSave()` expose
the existing content lifecycle; upload bytes before committing. Version handles
come from `document.version(number)`. PDF highlights and comment anchors are scoped
handles from `anchors()` / `createHighlight(options)`, with kind-checked edits and
deletion. `documents.byTeamSlug('ENG-42')` resolves a task reference.
`sharePermissions`, `permissionsToken` and `documents.validatePermissionsToken`
expose document access contracts.

`macro.githubPullRequests.byId(foreignEntityId)` reads stored GitHub snapshots;
`changes()` returns a changeset handle with `patch()`. `macro.entityMentions.create`
takes typed source/target references and returns a deletable mention handle.
`macro.unfurls.get(url)` and `bulk(urls)` read URL preview metadata.

`macro.apiKeys.create(name)` or `macro.apiKeys.create({ name, expiresAt })` returns `{ key, secret }`. Save the secret immediately;
the handle only retains metadata. It and `bot.createToken()` are refused to an
agent's program (ExecuteCode, a routine), whose results reach the model. `list()` and `key.delete()` manage keys.
`tokenForEmail(email)` exchanges credentials subject to ordinary server authorization;
an agent's program is refused.

`chat.send({ content, model, attachments, toolset })` starts a generation and returns
its chat, response message and cancellable stream handle. Use
`generation.message.refresh()` after it changes; reading an unfinished response
may report that it is not yet available. Tools can perform writes unless disabled.
`macro.ai.ledger({ from, until, agentSession, countedOnly, pageSize, maxItems })` streams the authenticated user's own AI usage ledger newest first, with hydrated handles to sessions, routines, teammates, and related entities.
`macro.ai.usage({ from, until, users, features })` reads admin-only AI usage summaries.

# Events

`macro.events` is always available. The default transport is a live SSE
stream — no public URL, persisted webhook, or signing secret required.

```ts
const macro = new Macro({
  token: process.env.MACRO_API_KEY,
});

const me = await macro.users.me();

macro.events.on('message.posted', async ({ metadata, target }) => {
  if (metadata.sender === me.id) return; // don't reply to ourselves
  if (target.type === 'channel') await target.message.reply('hi!');
  else await target.comment.reply('hi!');
});

const stop = await macro.events.listen();
// later: stop();
```

`listen()` opens `GET /events/stream` (falling back to the original
`GET /webhook/events/stream` on older servers) with the same `WebhookFilters`
model as persisted webhooks. If you omit `filters`, it derives one filter from
the event names already registered with `.on()`. Pass `scope: 'team'` for a
team workspace (defaults to `'user'`). It reconnects by itself; see
[guarantees](#delivery-guarantees) for what a reconnect can miss.

```ts
const stop = await macro.events.listen({
  resume: { lastEventId: await loadLastEventId() }, // optional: replay a gap
  onEventId: (id) => saveLastEventId(id),           // after the handlers ran
  onDrop: (at) => markGap(at),                      // once per drop
  onOpen: (at) => resyncSinceGap(),                 // first open and each reopen
  onHandlerError: (error) => log(error),            // the stream goes on
  onError: (error) => log(error),                   // the listener stopped
});
```

- `onOpen` is told each time the stream opens (the first time, and again after
  each drop); `onDrop` once per drop, however many reconnect attempts fail
  before it is back. Resync from history after a reopen, not at the drop: an
  event published between a resync and the reopen would reach neither.
- Every reconnect asks the server (`resume=true` with `Last-Event-ID`) to
  replay the events after the last one the stream saw; `resume.lastEventId`
  (one `onEventId` stored before a restart) does the same on the first
  connection; a reconnect before the first event replays from when the
  stream opened. The server replays the events it still holds from shortly
  before that id was minted, at most the last two minutes, and doesn't say
  when a gap was longer, so resync as well. The stream drops the repeats a
  replay brings; after a restart, drop repeats by id yourself. Persisted
  webhooks are the durable path.
- `onEventId` is told each event's SSE id (its broker event id) once its
  handlers are done, whether or not they succeeded, so an event that always
  fails is not replayed forever.
- A handler that throws goes to `onHandlerError` (logged otherwise) and the
  stream goes on. `onError` is told once if the listener stops on its own.
  Callbacks must not throw; one that does is ignored.
- Streams open with an `: open` comment and hear `event: heartbeat` (data
  `{}`, no id) about every 20 seconds; the SDK skips both, and neither moves
  the cursor.

### Subscribe (beta)

`macro.events.subscribe()` is the primitive `on()`/`listen()` are built on: an
async iterator of hydrated events, with a `cursor` (the last event's id) you
save to resume after a restart.

```ts
const stream = macro.events.subscribe({
  events: ['document.*', 'message.posted'], // names, family wildcards, or '*'
  ids: [channel],                           // optional: only these items
  entityTypes: ['document'],                // optional
  cursor: await load(),                     // optional: resume
  signal,                                   // optional: stop
});
for await (const event of stream) {
  if (event.event_type === 'document.created') console.log(event.document.id);
  await save(stream.cursor);
}
```

- `event.event_type` narrows `event.metadata` and the hydrated handles. A
  family the SDK has no hydrator for still arrives, with its raw `metadata`.
- The stream reconnects with backoff and resumes after its cursor
  (`resume=true` with `Last-Event-ID`), and never yields the same `event_id`
  twice within one stream (after a restart from a saved cursor, dedupe by
  `event_id` yourself). When the server reports the stream fell behind
  (`lagged`, with the last event it delivered) it reconnects at once from
  there.
- Replay covers at most the last two minutes, and a longer gap is not
  reported: resync through the list APIs, or use persisted webhooks for
  durable delivery.
- The loop ends without an error when `signal` aborts, you `break`, you call
  `stream.close()`, or the server revokes the credential
  (`stream.closeReason === 'revoked'`; reconnect with a fresh credential).
  `listen()` instead reconnects by itself when the credential is a token
  function (`auth: { type: 'user', token: () => getFreshToken() }`), which it
  resolves again on every reconnect. It stops and reports
  `EventStreamRevokedError` (with its `reason`) to `listen({ onError })`
  (logged otherwise) with a fixed token, when its bot was deleted, or after 3
  revoked closes in a row that each came within 2 minutes of connecting, with
  no event between them (its refreshed tokens are rejected too).
- `macro.events.catalog()` lists the events your credential can receive, with
  their entity types, who receives them and their stage.

`subscribe()` and `catalog()` are beta. A bot listens as the user it acts for.

### Delivery guarantees

- Order: events of one item arrive in order. There is no order across items
  or families.
- Streams: at least once across a gap of up to two minutes when you resume
  with your cursor (reconnects always do; `listen({ resume })` after a
  restart); best effort beyond it, and without either. Persisted webhooks: at
  least once.
- Upstream, Macro publishes an event after the change commits, at most once:
  a committed change can have no event. If you need certainty, reconcile with
  the list APIs.

Handlers receive the same hydrated payloads as webhook deliveries — ORM
handles for every entity the event names. When the listener is
an agent teammate, events from `listen()` also carry `traceparent` (W3C), a
span in the trace of the request that published the event, so a handler can
continue that trace. Other listeners, webhook deliveries and older servers
leave it undefined, and it is unvalidated.

Stable families: `document.*`, `channel.*`, `call.*` notifications,
`message.*`, `user.*` and `agent_session.*`. Preview families (shapes may still change; thin payloads you hydrate through
the handles):
`project.*`, `chat.*`, `database.*`, `form.*`, `initiative.*`,
`entity_property.*`/`entity_properties.*`, `property.*`/`property_option.*`,
`call.record_*`, `github_pull_request.*`, `document.content_changed` and
`document.appearance_changed`, and your own `email.*`, `calendar_event.*`,
`activity.*`, `notification.*`, `mention.*`, `team.*`, `bot.*` and
`github_webhook.*`. `macro.events.catalog()` is the authoritative list for
your credential. Message events (`posted`, `patched`, `deleted`, `mentioned`,
`attachment_created`, `attachment_removed`, `reaction_added`,
`reaction_removed`) cover channel messages, document comments and other
discussions alike: `metadata.parent` names the channel, document, call, CRM
record or initiative, and the hydrated `target` carries a `Channel` plus
`Message` (and the `Thread` for a reply), a `Document` plus `Comment`, a
`CallRecord` plus `CallMessage`, or a `DiscussionComment` (`type:
'discussion'`) for a CRM company, CRM contact or initiative.
`macro.events.onSelfMention` subscribes to
`message.mentioned` deliveries that name the caller.
`user.picture_changed` tells you a user's own profile picture changed (set or
removed) and is delivered only to the changed user's own workspaces; it hydrates
to the `User` and, when the picture is a static file, its `StaticImage` (`image`
is undefined when the picture was removed or set by URL).
Agent-session events describe a coding agent's life: `opened`, `turn_started`,
`turn_ended`, `settled` (a turn ended with nothing queued behind it),
`waiting_for_input` (the agent asked its owner a question), `input_received`,
`stopped`, `renamed`, and `deleted`. Each carries the session's identity and
hydrates to an `AgentSession` handle, the owner `User`, and, for a session
opened from a channel thread, the `Channel`, `Thread`, and magic-chip
`Message` the turn renders into.

```ts
macro.events.on('agent_session.settled', async ({ metadata, session, thread }) => {
  console.log(`${metadata.identity.bot_name} finished: ${metadata.last_turn?.excerpt}`);
  await thread?.reply(msg`Done — see ${session}`);
});
```

### Persisted webhooks

To receive the same events as HTTPS POSTs instead of (or in addition to) SSE,
register a webhook and pass a `webhookSecret` (or set `MACRO_WEBHOOK_SECRET`).
Use a framework like Hono or Express to handle the request; the SDK verifies
the signature and dispatches.

```ts
const macro = new Macro({
  token: process.env.MACRO_API_KEY,
  webhookSecret: process.env.MACRO_WEBHOOK_SECRET,
});

macro.events.on('message.posted', async ({ metadata, target }) => {
  if (metadata.sender === me.id || target.type !== 'channel') return;
  await target.message.reply('hi!');
});

// Hono
app.post('/webhook', (c) => macro.events.webhook()(c.req.raw));
```

Call chat events have `event.target.type === 'call'`, with a `CallRecord` in
`event.target.call` and a `CallMessage` in `event.target.message`. Read with
`content()`, or call `reply(body)`, `edit(body)`, and `delete()`. Replies always
join the call's single chat thread, even when responding to another reply.
`macro.calls.byId(callId).message(messageId)` creates the same lazy message handle.

# Upgrading to 0.2

Channel messages, document comments, and CRM company and contact comments share
one API, `/messages/{parent_type}/{parent_id}`, and the SDK entities follow it.
The old channel message, document comment, and CRM comment routes are removed
from the server in the same release, so 0.1 clients stop working against it.
The public `Channel`, `Message`, `Thread`, `Document`, `Company`, and `Contact`
methods keep their names; these details changed:

- `Channel.messages()` and `Channel.messagesAfter()` page with the structured
  `MessageCursor` and yield `Message` handles seeded from the shared message
  record (`mentions` are now populated from list reads too).
- `Channel.typing(action)` takes `'start' | 'stop'` and posts to
  `/messages/channel/{id}/typing`.
- `Message.from(client, channelId, record)` replaces `Message.from(client, record)`,
  `Message.fromReply`, and `Message.received`.
- `Comment` ids are message UUIDs: `Comment.commentId` is gone, `Comment.threadId()`
  is async and returns the root comment id, `Comment.edit` accepts a rich body, and
  `Comment.reply` exists. `Document.comment(body, { threadId })` takes a string
  thread id and a rich body; `Document.comments()` returns `{ thread: ThreadState,
  comments }` per live thread.
- `CrmComment` is a message-backed comment on its company or contact
  (`parent: { type: 'crm_company' | 'crm_contact', id }`). Its ids are message
  UUIDs (imported comments kept their old ids); `text`, `createdAt`,
  `updatedAt`, and `deletedAt` are lazy accessors; `threadId()` and `author()`
  are async; `edit` accepts a rich body; and `reply` exists. `owner`, `sender`,
  `order`, and `metadata` are gone. `Company.comments()` and
  `Contact.comments()` return `{ thread: ThreadState, comments }` per live
  thread; `comment(body, { threadId })` replaces `comment({ text, threadId })`;
  `commentById(id)` returns a handle; `editComment` and `deleteComment` are
  replaced by `CrmComment.edit` and `CrmComment.delete`. Deleting a thread's
  root keeps its replies, as it does for channel and document threads.
- Webhook and SSE events `channel.message_posted`, `channel.mentioned`,
  `channel.message_patched`, `channel.message_deleted`,
  `channel.message_attachment_created`, and `channel.message_attachment_removed`
  are replaced by `message.posted`, `message.mentioned`, `message.patched`,
  `message.deleted`, `message.attachment_created`, and
  `message.attachment_removed`. Their metadata carries `parent` instead of
  `channel_id`, and handlers receive `target` (see Events above) instead of
  `channel`/`message`/`thread`. `onSelfMention` handlers now receive
  `message.mentioned` events. Update persisted webhook filters accordingly.

Removed storage operations and their replacements: `getChannelMessages` →
`messageTimeline`; `getChannelMessagesCatchUp` → `messageTimeline` with
`activity_after`; `getThreadReplies` → `entityMessageGetThread`;
`getMessageWithContext` → `entityMessageGetMessage` / `messageTimeline` with
`around`; `postMessage` → `entityMessageCreate`; `patchMessage` →
`entityMessageEdit`; `deleteMessage` → `entityMessageDeleteMessage`;
`postReaction` → `entityMessageReact`; `postTyping` → `entityMessageTyping`;
`getDocumentComments` → `messageTimeline` + `entityMessageGetThread` on a
document parent; `createComment` → `entityMessageCreate`; `editComment` →
`entityMessageEdit`; `deleteComment` → `entityMessageDeleteMessage`;
`listCrmComments` → `messageTimeline` + `entityMessageGetThread` on a
`crm_company` or `crm_contact` parent; `createCrmComment` →
`entityMessageCreate`; `editCrmComment` → `entityMessageEdit`;
`deleteCrmComment` → `entityMessageDeleteMessage`.

# Developing

This section is just if you are contributing to the SDK.

## Releases

See [Releasing the SDK](RELEASING.md) for patch version bumps, npm setup,
and tag-triggered publishing. Agents can use the
[`release-sdk`](../../.agents/skills/release-sdk/SKILL.md) skill.

## Coverage checking

We have a coverage checker. It reads every generated function and ensures that
every client function that is generated is called by some hand-written function
in `src/`. If a generated function is not called, the coverage checker will fail
the build.

You can add exceptions for stuff OpenAPI covers that we don't want the sdk to
support by adding them to the `src/coverage/skipped.ts`. You can implement
support by adding a wrapper to the appropriate model. Every wrapped generated
method also needs a hand-assigned display verb in `src/utils/verbs.ts`; choose a
read verb for a POST that only reads. Coverage fails for missing or stale verb
entries as well as uncovered endpoints.

## Feature-flagged APIs (`@experimental`)

Tag any SDK method, class, property, or type that is gated behind a feature flag with `@experimental <feature-flag-name>` in its JSDoc (repeat the tag if multiple flags apply). Every `<feature-flag-name>` must match a key declared in the repository's root `feature-flags.json` (the source of truth served locally by flagPig and checked against PostHog in CI). `checks/checks/python/sdk_experimental_flags.py` (run by `just check` and CI) and `tests/experimental-flags.test.ts` fail on missing, malformed, or undeclared flags, and flagPig surfaces SDK-annotated methods alongside each flag in its dashboard and `just flagpig list` / `get`. Remove the `@experimental` tag in the same change that removes a flag from `feature-flags.json`.

## Events

Event names and payloads are **generated from the backend**: the Rust webhook
crate exposes a `WebhookEvent` union in the storage OpenAPI spec, and
`src/events/types.ts` derives `EventName` / `EventPayload` from it. A family
joins the union through `public_event_registry!` in
`crates/platform/events/event_stream/core/src/catalog.rs`. `subscribe()`, SSE (`listen()`)
and persisted webhooks (`webhook()`) dispatch the same union; one hydrator per
family in `src/events/hydrate/` attaches handles, and a family without one is
delivered raw.

### AI generation and decisions

Shared cognition endpoints are available through `macro.ai`. They use the
authenticated user's model access and AI allowance. For generation using only
supplied context, explicitly set `toolset: { type: 'none' }`:

```ts
const answer = await macro.ai.structuredCompletion({
  prompt: 'Summarize these supplied notes: ...',
  model: 'google/gemini-4-hydrogen',
  toolset: { type: 'none' },
  output_schema: {
    name: 'Summary',
    schema: {
      type: 'object',
      properties: { summary: { type: 'string' } },
      required: ['summary'],
    },
  },
});
const decision = await macro.ai.decide({
  input: { subject: 'Invoice due tomorrow', body: 'Please pay by Friday.' },
  questions: { needsAction: 'Does this ask the recipient to take action?' },
});
console.log(answer.outcome, decision.probabilities.needsAction);
```

Decision probabilities estimate yes independently for each named question; they
do not authorize any action. Structured completions with tools enabled can modify
data, so inspect `outcome` and `toolActivity` even when generation is interrupted.

### Workspace browsing

Use `macro.workspace.page(options)` for a bounded page or
`macro.workspace.list(options)` for lazy automatic pagination. Results include
existing entity handles plus generated API snapshots, so metadata does not
require a second request:

```ts
const page = await macro.workspace.page({
  includeTypes: ['document'],
  sortBy: 'recently_updated',
  limit: 5,
});
for (const item of page.items) {
  if (item.type === 'document') console.log(item.id, item.name);
}
console.log({ hasMore: page.hasMore, nextCursor: page.nextCursor });
```

The namespace supports documents (including tasks), AI chats, projects, email,
channels, channel threads, call records, calendar events and foreign entities.
Options preserve source scope through server-side type, time, property, task,
favorites, tag and inbox filters. Tags accept personal/team scopes and any/all
matching; ambiguous all-matches and unknown labels fail explicitly. Inbox names
resolve against all accessible inboxes, including delegated inboxes. `limit`
controls page size (default 50, maximum 500); break a `for await` loop to stop
without fetching another page. The TypeDoc namespace reference includes task,
date-window, signal-email and scoped-tag examples.

### Saved code executions

An execution is a lazy entity handle scoped to its agent session. Construct it
with the execution ID from an `ExecuteCode` receipt, then read fields on the handle:

```ts
const session = macro.agentSessions.byId(sessionId);
const execution = session.codeExecutions.byId(executionId);
const status = await execution.status();
const source = await execution.source();
const result = await execution.result();
const calls = await execution.calls();
await execution.refresh(); // Reload after a running execution changes.
```

Constructing the handle makes no request. Field reads share a cached record;
`refresh()` reloads it. `execution.session()` returns the parent session handle.
Every read remains authorized and scoped by both session and execution identity.

### Persistent code-execution reviews

A code execution can prepare a saved UI review and finish immediately. The review
is presented immediately through the ordinary ACP tool-call stream and remains
editable after the execution exits. `session.reviews.create(...)` uses the same
presentation without requiring a code execution. The session owner can
send one email, send all remaining emails, create a reviewed calendar event, or
answer a question. External actions only happen on submission.

```js
const execution = macro.agentSessions.byId(sessionId)
  .codeExecutions.byId(executionId);
const review = await execution.reviews.create({
  kind: 'email',
  title: 'Follow-up emails',
  drafts: people.map((person) => ({
    subject: 'Following up',
    body: `Hello ${person.name},\n\nThanks for joining us.`,
    to: [{ email: person.email, name: person.name }],
  })),
});
return { data: { prepared: people.length }, reviews: [await review.reference()] };
```

`execution.reviews.list()` returns fresh `SessionReview` handles.
`session.reviews.byId(id)` constructs a lazy handle; `review.items()` returns item
handles with `edit(draft)`, `submit()`, and `dismiss()` methods. `submitAll()` and
`dismissAll()` act on the pending items. Writes use the saved revision. After a
conflict, refresh and inspect the review; never automatically retry a send whose
outcome is unknown. These SDK methods have the same user authorization as the
ordinary API: review cards offer a user workflow, not a separate security grant.

### External chats and WhatsApp

Pair your personal account in Macro's External view first. Your WhatsApp chat
list (`whatsapp.chats()`) holds groups and direct chats; adding one makes an
independent `ExternalChat` entity (a group or a direct chat, with `provider`
`whatsapp`) with its own history and ordinary sharing, and its earlier messages
are imported from your phone. `externalChats.list()` returns every added chat
you can view; shared viewers can read without WhatsApp. Sending and media
uploads require your own connected account in the chat, using your personal
session or own API credential; only the owner sends in a direct chat, and bots
never send. Adding and removing require a personal bearer session. Each user is
limited to one send request per second across all chats.

```ts
const personal = new Macro({
  auth: { type: 'user', token: () => session.accessToken() },
});
let chat;
for (const entry of await personal.whatsapp.chats()) {
  if (await entry.canAdd()) {
    chat = await entry.add();
    break;
  }
}
if (chat && (await chat.canSend())) {
  const [someone] = await chat.participants();
  const send = await chat.send(
    {
      type: 'text',
      text: someone ? `Hello @${someone.mentionToken}` : 'Hello',
      mentions: someone ? [someone] : [],
    },
    { idempotencyKey: crypto.randomUUID() },
  );
  await send.refresh();
  console.log(await send.state());
}
for (const shared of await personal.externalChats.list()) {
  for await (const message of shared.messages()) console.log(await message.body());
}
```

Keep the same idempotency key when retrying the same request. A delivery state of
`unknown` must be reconciled; never automatically resend it. Uploads, quoted
messages, mentions, mutations, and delivery references must belong to the same chat.

## Live call media

Use `@macro-inc/sdk/calls/node` or `@macro-inc/sdk/calls/browser` for room
connections and screen sharing. Install the optional LiveKit runtime only when
using those helpers. The core import does not load or bundle call media code.
See [Call rooms](CALLS.md) for installation and examples.
