# Example programs

Every program here is in Macro's SDK language (the language topic has the rules). Copy turn_id from the current prompt's hidden invocation context into ExecuteCode, and choose acting_as explicitly: prefer requester, owner only when the request needs the session owner's access. One account authenticates every operation in the execution.

Every execution costs a model turn, so write the whole job as one program when its steps need no judgment from the person in between, and return what the answer needs (IDs, names, outcomes, failures). The language topic shows check-then-create; when it returns duplicates, tell the person nothing was created and ask whether to create the task anyway.

**List the person's tasks**

```typescript
// List the open tasks assigned to me, newest first, with their names and links.
export async function main({ macro }: CodeContext) {
  const me = await macro.myPrincipalId();
  const tasks: Task[] = [];
  for await (const item of macro.workspace.list({
    includeTypes: ['document'],
    df: { l: { dst: 'task' } },
    propf: { l: { pd: '00000001-0000-0000-0000-000000000001', et: 'TASK', v: { er: me } } },
    maxItems: 50,
  })) {
    if (item.type !== 'document') continue;
    tasks.push(macro.tasks.byId(item.id));
  }
  const summaries = await macro.tasks.summaries(tasks);
  const open = summaries.filter((summary) => !summary.completed);
  return {
    data: {
      tasks: open.map((summary) => ({ id: summary.task.id, name: summary.name, url: summary.task.webUrl() })),
      listed: tasks.length,
    },
  };
}
```

The `propf` filter is the task Assignees property holding the person; leave it out for every task they can see. `macro.workspace.list` yields `WorkspaceItem`, a union told apart by its `type` field (`'document'`, `'email'`, `'channel'`, …), not by `instanceof` or `tag`. Check `item.type` before reading a member's own fields: after `item.type === 'document'`, `item.name` and `item.subType` are there. A task comes back as a `'document'` item whose `entity` is a `Document` handle; reach the task with `macro.tasks.byId(item.id)`, and read many names at once with `macro.tasks.summaries(tasks)`.

**Update what a search finds**

```typescript
// Prefix every open task matching "onboarding" with [Q1].
export async function main({ macro }: CodeContext) {
  const renamed = [];
  for await (const task of macro.tasks.search('onboarding', { maxItems: 10 })) {
    if (await task.completed()) continue;
    const name = await task.name();
    if (name.startsWith('[Q1]')) continue;
    await task.rename(`[Q1] ${name}`);
    renamed.push({ id: task.id, name, url: task.webUrl() });
  }
  return { data: { renamed } };
}
```

**Fan out with a typed helper**

```typescript
// Summarize the four newest inbox threads: subject, sender, start of the latest message.
async function summarize(thread: EmailThread) {
  const [subject, messages] = await Promise.all([thread.subject(), thread.messages()]);
  const latest = messages[messages.length - 1];
  return {
    id: thread.id,
    subject,
    from: latest ? await latest.from() : null,
    preview: latest ? ((await latest.body()) ?? '').slice(0, 300) : '',
    url: thread.webUrl(),
  };
}

export async function main({ macro }: CodeContext) {
  const threads: EmailThread[] = [];
  for await (const thread of macro.email.inbox({ pageSize: 4 })) {
    threads.push(thread);
    if (threads.length === 4) break;
  }
  const outcomes = await Promise.allSettled(threads.map(summarize));
  return {
    data: outcomes.map((outcome, index) =>
      outcome.status === 'fulfilled' ? outcome.value : { id: threads[index].id, error: String(outcome.reason) },
    ),
  };
}
```

**Report each failure and keep going**

```typescript
// Apply a wording fix to three documents and report which edits failed.
export async function main({ macro }: CodeContext) {
  const ids = ['d-1', 'd-2', 'd-3'];
  const results = [];
  for (const id of ids) {
    const doc = macro.documents.byId(id);
    try {
      await doc.edit('Replace "Q4" with "Q1" everywhere.', { fast: true });
      results.push({ id, ok: true, error: null });
    } catch (error) {
      results.push({ id, ok: false, error: error instanceof Error ? error.message : String(error) });
    }
  }
  return { data: { results, failed: results.filter((result) => !result.ok).length } };
}
```

**Count by a computed key with a Map**

```typescript
// Count a pull request's linked tasks by owner.
export async function main({ macro }: CodeContext) {
  const tasks = await macro.tasks.forPullRequest('https://github.com/acme/app/pull/42');
  const summaries = await macro.tasks.summaries(tasks);
  const counts = new Map<string, number>();
  for (const summary of summaries) {
    const owner = summary.owner.id;
    counts.set(owner, (counts.get(owner) ?? 0) + 1);
  }
  const owners = [...counts].map(([owner, tasksOwned]) => ({ owner, tasksOwned }));
  return { data: { owners, total: summaries.length } };
}
```

**Mention a document in a message**

```typescript
// Tell the launch channel that the weekly notes are ready.
export async function main({ macro }: CodeContext) {
  const channel = macro.channels.byId('c-launch');
  const notes = macro.documents.byId('d-weekly-notes');
  const part = notes.toMention();
  const message = await channel.send({
    content: `The weekly notes are ready: ${part.tag}`,
    mentions: part.mention ? [part.mention] : [],
  });
  return { data: { messageId: message.id, url: message.webUrl() } };
}
```

**Create a task with an assignee and a due date**

```typescript
// Create a task for Dana due 15 January, unless no such user exists.
export async function main({ macro }: CodeContext) {
  const people = await macro.users.search('Dana');
  const assignee = people[0];
  if (!assignee) {
    return { data: { created: null, reason: 'No user matches "Dana".' } };
  }
  const task = await macro.tasks.create({
    name: 'Send the Q1 pricing brief',
    markdown: 'Draft is in the pricing folder.',
    assignees: [assignee],
    dueDate: new Date('2027-01-15'),
  });
  return { data: { created: { id: task.id, url: task.webUrl(), assignee: await assignee.name() } } };
}
```

**Look at a canvas you drew**

```typescript
// Create a canvas with a three-step launch flow and look at the result.
export async function main({ macro }: CodeContext) {
  const doc = await macro.documents.createCanvas({ name: 'Launch flow' });
  const canvas = doc.canvas();
  await canvas.edit('Draw three boxes left to right: Plan, Build, Ship, joined by arrows.');
  const image = await canvas.render();
  return { data: { id: doc.id, url: canvas.webUrl() }, images: [image] };
}
```

**Check back later**

```typescript
// Check on the deploy thread in ten minutes.
export async function main({ macro }: CodeContext) {
  const at = new Date(Date.now() + 10 * 60 * 1000).toISOString();
  const routine = await macro.routines.create({
    name: 'Check the 14:00 deploy',
    trigger: { type: 'once', at },
    steps: [
      {
        type: 'agent',
        instructions: 'Read the latest messages in the deploys channel and report whether the 14:00 deploy finished.',
      },
    ],
  });
  return { data: { routineId: routine.id, at } };
}
```

## Useful workflows

- For a workspace overview, fetch small `macro.workspace.page({ includeTypes: [type], limit: 3 })` pages per type concurrently, including agent_session when the person asks about agent work. Use `macro.search.all(query)` for mixed-entity name or content searches. A sample is not a category total. Tasks use `includeTypes: ['document']`, `df: { l: { dst: 'task' } }`.
- Search several precise phrases concurrently (code mode runs at most four searches at once and queues the rest), read the relevant documents, then calculate an aggregate in one execution, keeping query attribution, source IDs and sampling limits.
- Map `macro.ai.decide` over a bounded batch of fetched content; keep every error and tell estimates from facts. The ai topic has a complete program.
- Personalize many drafts with a template in `module`, persist one email review stack with `execution.reviews.create`, and return its reference. The module topic has the program.
- Start another agent's session only when the person asks for one, with `macro.agentSessions.createManaged`; return its id and check back later with a routine instead of waiting.
- Present what the program made, changed or found with `await execution.views.present(view)`, in the format of the PresentView schema in ExecuteCode's description.
