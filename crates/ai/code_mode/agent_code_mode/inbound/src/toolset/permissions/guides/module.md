# The module

`module` is optional, ordinary TypeScript for what the SDK language leaves out: libraries, templates, parsing, heavy text work. It runs apart from the program, with no Macro access, no credentials and no SDK, so nothing in it is checked against this agent's permissions.

- Export functions; the program calls each as `await module.<name>(...)`. A call is always a promise.
- Only plain data crosses, both ways: strings, numbers, booleans, `null`, arrays and plain objects. Read what the module needs in the program first; never pass an SDK object or a function.
- Import the preinstalled `handlebars`, or any npm package as `npm:<package>@<version>`.
- It reaches only the public internet, never a Macro host. Do Macro work in the program.
- It isn't type-checked. A syntax error in it fails the calls into it.

`module`:

```ts
import Handlebars from 'handlebars';
const template = Handlebars.compile('Hi {{name}},\n\nHere is the launch update for {{team}}.', {
  strict: true,
  noEscape: true,
});
export function render(input: { name: string; team: string }): string {
  return template(input);
}
```

`sdk`:

```typescript
// Prepare personalized launch-update drafts for review; nothing is sent.
export async function main({ execution, module }: CodeContext) {
  const recipients = [
    { name: 'Alex', email: 'alex@example.com', team: 'Design' },
    { name: 'Sam', email: 'sam@example.com', team: 'Sales' },
  ];
  const drafts = await Promise.all(
    recipients.map(async (person) => ({
      subject: 'Launch update',
      body: await module.render({ name: person.name, team: person.team }),
      to: [{ email: person.email, name: person.name }],
      cc: [],
      bcc: [],
      attachments: [],
    })),
  );
  const review = await execution.reviews.create({ kind: 'email', title: 'Launch updates', drafts });
  return { data: { prepared: drafts.length }, reviews: [await review.reference()] };
}
```

For Markdown email bodies `noEscape: true` keeps the Markdown; keep the default escaping for HTML. A review is an editable draft for the person, not a sent email; use recipients from the request or fetched sources, never invented ones.

The module can also take data the program read and give back text to write:

`module`:

```ts
export function digest(items: { name: string; owner: string; done: boolean }[]): string {
  const open = items.filter((item) => !item.done);
  const lines = open.map((item) => `- ${item.name} (${item.owner})`);
  return ['# Task digest', '', ...lines, '', `${items.length - open.length} done, ${open.length} open.`].join('\n');
}
```

`sdk`:

```typescript
// Write a digest of the tasks linked to a pull request and share it in a channel.
export async function main({ macro, module }: CodeContext) {
  const tasks = await macro.tasks.forPullRequest('https://github.com/acme/app/pull/42');
  const summaries = await macro.tasks.summaries(tasks);
  const items = await Promise.all(
    summaries.map(async (summary) => ({
      name: summary.name,
      owner: await summary.owner.name(),
      done: summary.completed,
    })),
  );
  const markdown = await module.digest(items);
  const doc = await macro.documents.create({ name: 'PR 42 task digest', markdown });
  const message = await macro.channels.byId('c-eng').send(`Task digest for PR 42: ${doc.webUrl()}`);
  return { data: { documentId: doc.id, url: doc.webUrl(), messageId: message.id, tasks: items.length } };
}
```
