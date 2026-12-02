# agent-language (spike)

A small JavaScript subset that agents write programs in, against Macro's
hand-written SDK (`macro.tasks.create(...)`, `macro.tasks.byId(id).setStatus(...)`),
plus the two programs that make it useful for permissions:

- an **acceptor**: is this program in the language? If not, where, and which rule;
- a **static analyzer**, configured with a namespace description: which SDK
  methods can this program call? It refuses programs whose calls it can't
  resolve exactly, so a permission policy (method name -> allow | ask | deny)
  can be decided before the run. The program then runs as ordinary JavaScript;
  the per-request runtime check stays as the backstop.

Nothing here is wired into the product.

| File | What |
| --- | --- |
| [GRAMMAR.md](GRAMMAR.md) | The grammar (EBNF), what it leaves out, and the ESTree allow-list |
| [RULES.md](RULES.md) | Design decisions, the numbered static and typing rules, the runtime contract, examples |
| `src/accept.ts` | The acceptor: acorn parse, then an allow-list walk enforcing the grammar and rules S, F, D, B |
| `src/analyze.ts` | The analyzer: rules T over a config; reports every reachable SDK method |
| `src/config.ts` | The config format and its checks (T9) |
| `src/language.ts` | Banned names, builtins, data methods |
| `src/cli.ts` | Command line |
| `config/sdk-slice.json` | A sample config modeled on a slice of `packages/sdk` (tasks, documents, channels and messages, users) |
| `test/` | `bun test`: the corpus in `test/corpus/` and the examples in RULES.md |

## Running

Bun comes from the repository's nix shell (`nix develop` at the repository root).

```sh
cd packages/agent-language
bun install
bun test

bun src/cli.ts accept program.js           # accepted / rejected file:line:col [RULE] message
bun src/cli.ts analyze program.js          # with config/sdk-slice.json
bun src/cli.ts analyze --config my.json --json program.js
echo 'await macro.tasks.byId("t1").setStatus("done")' | bun src/cli.ts analyze -
```

Exit codes: 0 accepted/analyzable, 1 rejected, 2 bad usage or bad config.

The corpus files in `test/corpus/` are deliberately odd JavaScript (rejected
programs, unused bindings), so the repository's Biome check flags them if they
are ever part of a pull request; the source and tests in `src/` and `test/*.ts`
pass it.

Example, with `program.js`:

```js
const finish = async (task, note) => {
  await task.setStatus("done");
  await task.comment(note);
};
for (const id of ["t-1", "t-2"]) {
  await finish(macro.tasks.byId(id), `closed ${id}`);
}
```

```
$ bun src/cli.ts analyze program.js
analyzable program.js: may call 3 method(s)
  Document.comment (on Task)  at 3:14
  Task.setStatus (on Task)  at 2:14
  tasks.byId  at 6:28
```

## The config

```json
{
  "root": "macro",
  "namespaces": {
    "tasks": {
      "methods": {
        "byId": { "returns": { "handle": "Task" }, "sync": true },
        "create": { "returns": { "handle": "Task" } },
        "forPullRequest": { "returns": { "handles": "Task" } }
      },
      "namespaces": {}
    }
  },
  "handles": {
    "Document": { "props": ["id"], "methods": { "rename": { "returns": "data" } } },
    "Task": { "extends": "Document", "methods": { "setStatus": { "returns": "data" } } }
  }
}
```

`returns` is `"data"` (plain JSON-like, no handle inside), `"mixed"` (data with
handles inside; only passed back to the SDK), `{ "handle": T }`, or
`{ "handles": T }`. Methods are async unless `sync: true` (selectors such as
`byId` that build a handle locally). A real config would be generated from the
SDK with the type checker; the sample is written by hand.

## How the analysis works, briefly

- Every SDK call is a chain written out from the root, so the method is in the
  text (`macro.tasks.create`), or a static method name on a value whose handle
  type is known (`Task.setStatus`).
- Handles can't be stored in `const`/`let`, data, or returned; the only names
  that hold one are function parameters. Named functions are top level, called
  only directly, and can't recurse, so the analyzer analyzes each once per
  tuple of argument kinds.
- Functions inside data are never called: data can't be called, passed as a
  callback, or assigned onto; objects the program makes carry no hooks
  (`then`, `toString`, `toJSON` are banned names) and no own property named
  like a data method (`{ join: f }` is refused), so `x.join()` is always the
  builtin. Computed access on data may reach `Function`, but nothing can call
  it.
- Every call written anywhere counts, branches included: the analysis can
  over-report, never under-report.

## Open questions for Eric

Each with what the spike does now.

1. **Sync selectors.** "Everything async" is implemented as: every method that
   makes a request is async and must be awaited; selectors (`byId`, `message(id)`)
   stay sync, as in the real SDK, because chaining needs them. The alternative
   (make selectors async too) forces `(await macro.tasks.byId(id)).update()`
   everywhere. Recommendation: keep selectors sync.
2. **`const` holding a handle.** Banned, per "aliasing only in functions".
   It would be exactly as analyzable as a parameter (the kind is known where
   it's bound), and it's what models write first:
   `const t = await macro.tasks.create(...)`. Today they must write
   `(await macro.tasks.create(...)).setStatus(...)` or a helper function.
   Recommendation: try agents on the strict version first; allow `const` if
   they stumble.
3. **Iterating handle lists.** A list of handles has only `.map` and
   `.length`, so it is processed in parallel with
   `Promise.all(list.map(async (t) => ...))`; there is no sequential
   `for (const t of list)` (a loop variable would be aliasing outside a
   function). Allow `for-of` over handles?
4. **Results with handles inside** (`tasks.findSimilar` returns
   `{ task: Task, ... }[]`, `Document.comments`) are `mixed` and unusable except
   as SDK arguments. Recommendation: such methods return ids and plain data,
   or the config describes their shape.
5. **Streams.** `search` and `list` return async generators; not modeled.
   Options: `for await` (another binding form) or array-returning variants.
6. **Policy names for inherited methods.** `rename` on a `Task` reports
   `Document.rename` (the declaring class), with `Task` as the receiver. Should
   a policy be able to say `Task.rename` separately?
7. **No dynamic-key objects.** No member assignment, no computed keys, no
   `Object.fromEntries`, no `JSON.parse` reviver: programs can't build a map
   keyed by a runtime string. That keeps functions from landing under hook or
   data-method names (`then`, `join`) without relying on the sandbox. If agents
   need maps, add a `Map`-free helper in the SDK, or allow
   `Object.fromEntries` and rely on the runtime lockdown (RULES.md R2).
8. **Regular expressions** are left out (string methods cover most uses).
9. **Runtime contract.** The sandbox must run the text as an ES module body
   (RULES.md R1) and should lock down `Function`/`eval` (R2). Not built here.

## Prior art

`packages/code-mode-sdk/src/js-tools/analyze.ts` on the agent permissions
branch analyzes opencode's dialect: it only proves `tools.<service>.<op>(...)`
calls on JSON results, because that interpreter has no handles. This language
adds handles, async and aliasing in functions, and runs as plain JavaScript
instead of in an interpreter.
