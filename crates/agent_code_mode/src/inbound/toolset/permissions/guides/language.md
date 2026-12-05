# Macro's SDK language

ExecuteCode takes two pieces:

- `sdk`, the program: the only code that touches Macro, in Macro's SDK language. The language is TypeScript minus the few things that would hide which SDK methods a program calls. Before it runs, it is analyzed for every SDK method it may call, each is checked against this agent's permissions, and it is type-checked against the SDK.
- `module`, optional: ordinary TypeScript for libraries and heavy text work, with no Macro access. The program calls its exports as `await module.<name>(...)` with plain data. See the module topic.

```typescript
// Rename the onboarding task and return its link.
export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('t-onboarding');
  await task.rename('Onboarding checklist');
  return { data: { id: task.id, url: task.webUrl() } };
}
```

The program has exactly one export, `export async function main({ ... }: CodeContext)`, naming only the parameters it uses of `macro`, `session`, `execution` and `module`. Helper functions and constants may sit at the top level beside it. Start with a one-line comment saying what it does.

## What you can use

Your usual habits work: `const`/`let`, `await`, arrow functions and `function` declarations, `if`/`else`, `for…of`, `for await…of`, `for (let i…)`, `while`, `break`, `continue`, `try`/`catch`/`finally`, `throw`, destructuring, spread, template strings, `?.`, `??`, regular expressions, `.map`/`.filter`/`.find`/`.reduce` and the other string and array methods, `Promise.all`/`allSettled`, `Map`, `Set`, `Date`, `JSON`, `Math`, `Object.keys`/`values`/`entries`/`fromEntries`, `console.log`, type annotations, `as` and `!`.

## The rules that differ from ordinary TypeScript

1. **Four names come from outside:** `macro`, `session`, `execution`, `module`. No imports (SDK class names such as `Task` and `Document` are already types), no `fetch` (use `macro.web.fetch(url)`, or `module`), no `globalThis`, no `new Macro(...)`, no token. `msg` and `here` are SDK imports, so they are unavailable: mention an item with `item.toMention()`, which gives `{ tag, mention }`.
2. **Call SDK methods by name, with a dot, where you use them:** `macro.tasks.create(...)`, `task.rename(...)`. Never `macro['tasks']`, never a method kept without calling it (`const create = macro.tasks.create`), never `.call`, `.apply` or `.bind`. To reuse a call, wrap it: `const create = (name: string) => macro.tasks.create({ name });`.
3. **SDK objects are ordinary values:** keep them in variables, arrays and objects, and pass them to your own functions. A parameter that receives one names its class; a parameter with no type, or a data type, holds plain data only:

   ```typescript
   // Leave the same note on a task and on its spec.
   async function note(item: Task | Document, text: string) {
     await item.comment(text);
     return item.webUrl();
   }

   export async function main({ macro }: CodeContext) {
     const urls = [
       await note(macro.tasks.byId('t-9'), 'Spec updated.'),
       await note(macro.documents.byId('d-spec'), 'Linked from the task.'),
     ];
     return { data: { urls } };
   }
   ```

4. **A variable keeps one kind of value.** An array holds SDK objects or plain data, not both. Something that starts empty and later holds an SDK object says so: `let found: Task | null = null;`, `const tasks: Task[] = [];`. Two classes in one variable need a union: `let item: Task | Document`. Use `null` for "nothing", not a string.
5. **Plain data is anything JSON-like.** Read it by fixed names (`item.title`, `item['due-date']`) or numbers (`items[0]`, `items[i]`). For a key computed at run time use a `Map` or `Object.entries`; reading `counts[status]` with a string key is refused (writing `counts[status] = 1` is fine). Read a field named like a built-in method (`at`, `values`, `filter`, `sort`, `link`, …) through a conversion: `String(trigger.at)`.
6. **`module` gets and returns plain data:** read what it needs first, `await module.render({ name: await doc.name() })`, never `module.render(doc)`.
7. **Return `{ data }` with plain data only:** `task.id`, `await task.name()`, `task.webUrl()`, never the task itself. Optional `reviews: [await review.reference()]` and `images: [await canvas.render()]` (at most two).
8. **Await every call you start,** directly or through `Promise.all`.
9. **End every statement with `;`.** A line break never ends one.
10. **Not available:** classes, `this`, `new` (except `Date`, `Map`, `Set`, `Error`), `function` expressions, generators, `switch` (use `if`/`else if`), labels, `var`, getters and setters, functions stored in objects or passed to your own functions (built-in methods such as `map` and `then` take them), tagged templates, `delete`, `in`, `instanceof` (except `error instanceof Error`; tell a union's members apart by its `type` field, as `item.type === 'document'`), bitwise operators, `do…while`, `for…in` and optional calls (`f?.()`).

A routine's code step (`macro.routines.create` with a code step) is still a TypeScript module in a string; these rules are for ExecuteCode's `sdk` only.

## Check, then act, in one program

Put the check and the action in one program instead of checking in one execution and acting in the next. This one creates the task only when no similar task exists:

```typescript
// Create the login-redirect task unless a similar task already exists.
export async function main({ macro }: CodeContext) {
  const title = 'Fix login redirect loop';
  const body = 'Signing in from a deep link returns to the login page.';
  const similar = await macro.tasks.findSimilar({ title, body });
  const duplicates = similar.filter((match) => match.similarity >= 0.85);
  if (duplicates.length > 0) {
    return {
      data: {
        created: null,
        duplicates: duplicates.map((match) => ({ id: match.task.id, name: match.name, similarity: match.similarity })),
      },
    };
  }
  const task = await macro.tasks.create({ name: title, markdown: body });
  return { data: { created: { id: task.id, name: title, url: task.webUrl() }, duplicates: [] } };
}
```

Its permission check covers both branches: `tasks.findSimilar` and `tasks.create` are checked before anything runs, so a denied `tasks.create` refuses the program even when it would have found a duplicate.

## When a program comes back refused

Nothing has run. The errors topic shows how to read the message and fix it.
