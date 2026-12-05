# Reading a refused program

A program that can't be analyzed comes back before anything runs, with each problem in this shape:

```text
error[E-ARG] 8:16
      await finish(task, 'done');
                   ^^^^
found: a Task passed to `finish`, whose first parameter `item` has no type and so is plain data (declared at 2:23)
why:   a parameter's type tells the checker what it holds
write: give `item` the type it holds: `item: Task`
```

`LINE:COL` and the carets point at the problem; `found` says what is there, `why` the rule, and `write` the allowed form, in your program's own names. Apply every `write` line, then send the whole corrected program again (there is no `revise` here). The parser stops at its first error, except that every missing `;` is listed at once; the analyzer lists up to 20. After the analysis passes, the program is type-checked against the SDK, and type errors come back with their line numbers the same way.

A permission refusal is different: the program was fine, but a method it may call is set to deny for this agent, or the person declined it. Don't rewrite the program to reach the same result another way; tell the person, and use ShowPermissions or ChangePermissions if they want to change what this agent may do.

## The common ones

| Code | You wrote | Write instead |
| --- | --- | --- |
| E-SEMI | a statement without `;` | add `;` at each place listed |
| E-IMPORT | `import … from '…'` | nothing for SDK types (`Task` is already a type); move library code into `module` |
| E-NAME | `fetch(url)`, `globalThis`, a name nobody declared | `macro.web.fetch(url)`, or move it into `module` |
| E-UNCALLED | `const create = macro.tasks.create;` | call it where you need it, or wrap it: `const create = (name: string) => macro.tasks.create({ name });` |
| E-INDEX | `macro['tasks']` | `macro.tasks` |
| E-NOMEMBER | a method the class doesn't have | one the message lists; read the class with ReadCodeDocs |
| E-ARG | an SDK object passed to an untyped parameter | type the parameter with its class: `(item: Task)` |
| E-KIND | an SDK object pushed into an array of data, or the reverse | push the data you need (`{ id: task.id }`), or a second array: `const tasks: Task[] = [];` |
| E-MIXED | `cond ? macro.tasks.byId(id) : 'none'` | `cond ? macro.tasks.byId(id) : null` |
| E-KEY | `counts[status]` with a string key | `counts.get(status)` on a `Map`, or `Object.entries(counts)` |
| E-RAW | `{ at: trigger.at }` | `{ at: String(trigger.at) }` |
| E-RESULT | `return { data: task };` | `return { data: { id: task.id, url: task.webUrl() } };` |
| E-MODULEARG | `module.render(doc)` | `module.render({ name: await doc.name() })` |
| E-FN | a function passed to your own function | write the steps where they happen |
| E-FLOAT | `task.rename(title);` without `await` | `await task.rename(title);` |
| E-SDKARG | a promise passed to the SDK: `.send(doc.name())` | `.send(await doc.name())` |
| E-OPTCALL | `item.title?.()` | the method the reference shows: `await item.name()` |
| E-UNKNOWN | `error.response` on a caught value | `error instanceof Error ? error.message : String(error)` |
| E-INSTANCEOF | `item.entity instanceof Document` | the union's `type` field: `item.type === 'document'` |
| E-SWITCH, E-VAR, E-IN, … | a construct the language leaves out | what the message's `write` line says |

## A fix, start to finish

This program pushes tasks into an array that already holds data:

```text
error[E-KIND] 7:20
          results.push(task);
                       ^^^^
found: a Task pushed into `results`, which holds plain data (decided at 5:5, where `{ id: task.id, name: await task.name() }` was pushed)
why:   an array holds SDK objects or plain data, not both
write: push the data you need (`results.push({ id: task.id })`), or use a second array for tasks: `const tasks: Task[] = [];`
```

Keep the tasks in their own typed array, and return only data:

```typescript
// List the open tasks about the launch.
export async function main({ macro }: CodeContext) {
  const tasks: Task[] = [];
  for await (const task of macro.tasks.search('launch', { maxItems: 20 })) {
    if (!(await task.completed())) tasks.push(task);
  }
  const results = await Promise.all(
    tasks.map(async (task) => ({ id: task.id, name: await task.name(), url: task.webUrl() })),
  );
  return { data: { results } };
}
```
