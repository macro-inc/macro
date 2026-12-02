# The agent language: rules

A small subset of JavaScript in which agents write programs against Macro's
hand-written SDK. Every accepted program is ordinary JavaScript and runs
unchanged in the sandbox. The point of the subset is that a static analysis
can list **every SDK method a program can call**, exactly, before it runs, so
a permission policy (method name -> allow | ask | deny) can be decided up
front. The per-request runtime check stays as the backstop.

Three layers, each enforced by one program in this directory:

| Layer | What it fixes | Needs a namespace config? | Enforced by |
| --- | --- | --- | --- |
| Grammar ([GRAMMAR.md](GRAMMAR.md)) | which syntax exists | no | `accept` |
| Static rules S, F, D, B (section 2) | names, scopes, functions, data, builtins | no | `accept` |
| Typing rules T (section 3) | what each value is: data, handle, promise; which method each call is | yes | `analyze` |

A program is **accepted** when it passes the grammar in [GRAMMAR.md](GRAMMAR.md) and the S/F/D/B rules. It
is **analyzable** under a config when it is accepted and also passes the T
rules; the analysis is then the set of SDK methods it can call.

## 1. Design decisions

1. **Forced chaining.** An SDK method is only ever reached by a chain that
   starts at the root and names every step: `macro.tasks.create(...)`,
   `macro.tasks.byId(id).setStatus("done")`. Namespaces (`macro`,
   `macro.tasks`) and methods are not values: they cannot be stored, passed,
   returned, or read without being called. So the method a call reaches is
   written out in the program text.
2. **Handles vs data.** Every value has a static kind. *Data* is plain
   JSON-like values (strings, numbers, booleans, null, arrays, objects, Dates).
   A *handle* is an SDK object with methods (`Task`, `Document`). The config
   says, for each method, whether it returns data, a handle of type `T`, or a
   list of handles of type `T`. Data can never be used to reach the SDK; a
   handle is reached only through chains and parameters, so its type is always
   known.
3. **Aliasing only in functions.** A handle never gets a name from `const`,
   `let`, `for`, or `catch`. The only names that may hold a handle are
   function parameters: of a named top-level function, or of an inline arrow
   passed to `.map` over a list of handles. Each call site binds the parameter
   to one statically known type, and the analyzer analyzes the function once
   per distinct argument type (no recursion, so this terminates).
4. **Everything that does something is async; `await` only.** Every SDK
   method that does work (makes a request) is async in the config and its
   result must be consumed with `await` (directly, or through
   `Promise.all`). The only synchronous SDK calls are *selectors*, which build
   a handle locally (`byId`, `version(n)`): they are what makes chaining work
   (`macro.tasks.byId(id).update(...)`), exactly as in the real SDK. We chose
   `await` over `.then` because: it is one way to sequence, not two; `.then`
   takes a callback, which would be a second way to alias a handle; `.then`
   on a selector's (synchronous) result throws at runtime; and banning `then`
   as a name everywhere closes the thenable hook (`await {then: f}` calls
   `f`). Chaining through an async handle-returning method uses parentheses:
   `(await macro.documents.byTeamSlug(s)).rename("x")`. No promise may float:
   every call finishes before the program returns, so a run's record of calls
   is complete.
5. **Functions inside data are never called.** Data may hold function
   values: computed access (`""[k][k]` with `k = "constructor"`) reaches the
   `Function` constructor, and a static read reaches builtins (`[].values`).
   The invariant is that no such value can sit where something calls it.
   Program syntax calls only the five callee forms (S8); a data method is
   called by name (B2), and no object the program makes has an own property
   with a data method's name (D5) or a hook name (D1), so `x.join(...)` always
   runs the builtin `join`; callbacks are always inline arrows; prototypes are
   never written (S5); and nothing attaches a function under a runtime-chosen
   key (no `Object.fromEntries`, no `JSON.parse` reviver).
6. **Parser.** We parse with acorn (a spec-conformant ECMAScript parser) and
   then accept only an allow-list of ESTree node types and fields (GRAMMAR.md's
   ESTree table). A hand-written parser would make the grammar and the parser one
   artifact, but would reimplement automatic semicolon insertion, template
   literals and Unicode identifiers, which is where parsers disagree with V8;
   acorn already agrees with V8 on them, and the allow-list is small enough to
   audit. Anything acorn produces that is not in the table is rejected, so
   new JavaScript syntax is rejected by default.

## 2. Static rules (config-free; enforced by `accept`)

Parts of S8, D2 and B2 depend on whether a value is data or a handle; `analyze`
checks those parts, with the same rule ids (`accept` checks B2 only when the
receiver is written as data, such as a literal).

Errors are reported one at a time: the first in a walk of the tree in source
order, an enclosing node before the nodes inside it, the grammar and these
rules before the typing rules. Some violations are already JavaScript early
errors, which acorn reports as `parse`: `break` outside a loop (S7), a name
declared twice in one scope or a duplicate parameter (S2), `await` in a
non-async function.

Each rule: the rule, then why.

### Names and scopes (S)

- **S1.** Every identifier reference resolves to a binding declared earlier
  in the text in an enclosing scope, or is the root name (`macro`), or is a
  builtin name in a position B1 allows. *Why: there are no ambient globals
  (`globalThis`, `eval`, `Function`, `fetch`, `Deno`, `require`,
  `arguments`, `Reflect`, `Proxy`...), so the root is the only way out of the
  program.*
- **S2.** No binding may reuse a name already in scope, the root name, a
  builtin name (`Promise`, `JSON`, `Object`, `Array`, `Math`, `String`,
  `Number`, `Boolean`, `Date`), or `undefined` (no shadowing), checked in text
  order. Other globals (`Reflect`, `Symbol`) are unbound (S1), so their names
  are free. *Why: a name means one thing everywhere, so a reader and the
  analyzer resolve it the same way.*
- **S3.** Scopes are JavaScript's block scopes. A name is visible from the end
  of its declaration to the end of its block; using it earlier (including in
  its own initializer) is rejected. *Why: no temporal-dead-zone surprises and
  no hoisting; textual order is evaluation order for declarations.*
- **S4.** `const` bindings, parameters, loop variables and catch bindings are
  never assigned. *Why: their value, and so their kind, is fixed where they
  are bound.*
- **S5.** Only `let` bindings are assigned (`=`, compound, `++`, `--`). There
  is no assignment to members (`a.b = c`, `a[k] = c`) at all. *Why: member
  assignment can write to prototypes reached through computed access
  (`o["__proto__"].padStart = ...`), which turns inert data into callable
  hooks; building data with literals is enough.*
- **S6.** The root name appears only as the head of a static member chain
  (`macro.x.y`) that ends in a call (`macro.x.y(...)`): never alone, never
  read, passed or spread without a call, and with no computed access (`[...]`)
  and no `?.` before that call. *Why: `macro` and its namespaces are not
  values, and every step to a method is written out (decision 1).*
- **S7.** `break` and `continue` appear only inside a `for-of` body, and not
  inside a function nested in it. *Why: no labels and no other loops.*
- **S8.** A call's callee is exactly one of: a member chain from the root
  (T1), a static method name on a handle (T2), a builtin (B1), the name of a
  named function (F2), or a static data-method name on data (B2). In
  particular a parameter, a `const`, or the result of another call is never
  called (`f()`, `g()()`). *Why: every call is one of five kinds, each of which
  the analyzer can resolve.*

### Functions (F)

- **F1.** A named function is declared only at the program's top level, as
  `const name = [async] (a, b) => body`. *Why: one way to write a function,
  in one place, so the call graph is easy to read.*
- **F2.** A named function's name is used only as the callee of a direct call,
  `name(...)`. It is never read, passed, stored, returned, or compared. A
  function body calls only functions declared before it, so there is no
  recursion. *Why: every invocation of every function is a visible call site,
  and analyzing functions by inlining terminates.*
- **F3.** An inline arrow appears only as a callback argument of a data method
  that takes one (B2) or of `.map` on a list of handles (T6). It is never
  stored, returned, or passed anywhere else (not to SDK methods, not to user
  functions, not to `Promise.all`). *Why: callbacks run only through a fixed
  set of well-understood builtins, and an arrow passed to the SDK could be
  called back with values we can't see.*
- **F4.** Parameters are plain identifiers: no defaults, rest, or
  destructuring. *Why: a parameter binds exactly the argument at its position.*
- **F5.** `return` inside a function returns from it; `return` at the top
  level ends the program, and its value is the program's result. *Why: the
  program is the body of an async function (R1).*

### Data (D)

- **D1.** These property names are banned everywhere: as a static member
  (`x.name`), an object key, a destructuring key, and a string-literal computed
  key (`x["name"]`): `constructor`, `prototype`, `__proto__`,
  `__defineGetter__`, `__defineSetter__`, `__lookupGetter__`,
  `__lookupSetter__`, `caller`, `callee`, `arguments`, `call`, `apply`,
  `bind`, `then`, `catch`, `finally`, `toString`, `valueOf`, `toJSON`.
  *Why: these are the routes from a value to the `Function` constructor, to a
  rebinding of `this`, or to a hook that JavaScript calls implicitly (await,
  coercion, `JSON.stringify`).*
- **D2.** Computed access `x[e]` and optional access `x?.y` / `x?.[e]` are
  allowed only on data (T5) and give data. *Why: a computed key can reach
  anything, including `constructor`, but the result is inert (decision 5).*
- **D3.** Object literals have plain keys (identifier or string), shorthand
  properties, and spread; no computed keys, methods, getters, setters, or
  `__proto__`. Array literals have no holes. *Why: an object the program
  builds is plain data with no hooks.*
- **D4.** A call whose callee is reached through computed access (`x[k](...)`)
  or optional call (`x?.()`) is rejected. *Why: the callee must be named.*
- **D5.** A data method's name (B2: `join`, `map`, `replaceAll`...) is never an
  object-literal key, plain, quoted, or shorthand (`{ join }`). Destructuring
  keys and reads are fine. *Why: `{ join: f }.join(...)` would call `f` while
  the analyzer sees the builtin `join`; with D5, a data method call on data
  always runs the builtin (decision 5).*

### Builtins (B)

- **B1.** The builtins are called directly, as written, and never read,
  passed, or stored:
  `Promise.all`, `JSON.stringify`, `JSON.parse`, `Object.keys`,
  `Object.values`, `Object.entries`, `Array.isArray`, `Math.min`,
  `Math.max`, `Math.floor`, `Math.ceil`, `Math.round`, `Math.abs`,
  `String`, `Number`, `Boolean`, `Date.now`, and `new Date(...)`.
  `JSON.stringify`'s second argument, if any, is the literal `null`.
  `JSON.parse` takes no reviver.
  *Why: a closed list we can audit; none of them reaches the SDK or calls a
  function argument; the argument positions that JavaScript would call
  (`JSON.stringify`'s replacer, `replaceAll`'s replacer, `JSON.parse`'s
  reviver) can't hold a function, and a reviver could attach a function under
  any key, `then` included (decision 5).*
- **B2.** Data methods, called on data with static names:
  - strings and arrays: `at`, `concat`, `includes`, `indexOf`, `slice`,
    `length` (a property, not a call);
  - strings: `split`, `trim`, `trimStart`, `trimEnd`, `toLowerCase`,
    `toUpperCase`, `startsWith`, `endsWith`, `replaceAll` (its second
    argument a string literal or template, never a function), `padStart`,
    `padEnd`, `repeat`;
  - arrays: `join`, `push`, `flat`, `reverse`, and with an inline arrow
    callback: `map`, `filter`, `find`, `findIndex`, `some`, `every`,
    `flatMap`, `reduce`, `sort`, `forEach`;
  - dates: `toISOString`, `getTime`.

  A callback argument must be an inline arrow; `sort()` may have none. A data
  method may be read without a call (`"x".trim`); the value is inert (S8).
  *Why: these are the operations
  agent programs actually need; each calls nothing but its own arrow.*
- **B3.** `new` appears only as `new Date(...)`. *Why: the SDK takes dates;
  no other constructor is needed.*

## 3. Typing rules (config-dependent; enforced by `analyze`)

The config (see `README.md` and `src/config.ts`) declares a tree of
namespaces under the root and a set of handle types. Each namespace and handle
type has **methods**, each with `returns` (`"data"`, `{ "handle": T }`,
`{ "handles": T }`, or `"mixed"`: data with handles inside, such as
`tasks.findSimilar`'s `{ task, score }[]`) and `sync` (true only for selectors; default false), and
handle types may have data **props** (`id`) and may `extend` another handle
type.

Kinds of values: `Data`, `Handle(T)`, `Handles(T)` (a list of handles),
`Promise(k)`, and `Mixed` (a value that mixes handles and data, such as
`[macro.users.byId(a)]`; usable only as an SDK argument).

- **T1. Forced chaining.** A member chain starting at the root walks the
  config's namespace tree with static names (no `?.`, no computed access) and
  must end in a call of a method of the namespace it reached:
  `macro.ns1.ns2.method(args)`. Anything else (an unknown name, a namespace
  read without a call, a method read without a call) is rejected. *Why: the
  method is written out in full.*
- **T2. Handle calls.** `h.m(args)` where `h : Handle(T)` must name a method
  `m` of `T` or a type `T` extends. `h.p` without a call must name a prop of
  `T` or a type it extends, and gives `Data`. *Why: a handle's type is always known, so its method
  is too.*
- **T3. Call kinds.** A call of a method with `sync: true` has the kind its
  `returns` gives. A call of any other method has kind `Promise(k)`. A call
  of an `async` named function has kind `Promise(Data)`; of a non-async one,
  the kind of its body's result, which must be `Data` or `Promise(Data)` (T5).
- **T4. Await.** `await e` requires `e : Promise(k)` and gives `k`. A promise
  appears only as the operand of `await`, as an element of `Promise.all`'s
  argument, as an inline arrow's result (in `.map`), or as a named function's
  or inline arrow's return value (not the program's: its result is data). An
  arrow returns a promise on all of its paths or on none, and `.map`'s arrow
  never returns a list of promises (`Promise.all` awaits one level). *Why: no
  promise floats; every call finishes before the program ends.*
- **T5. Handles are not data.** A `Handle`, `Handles`, or `Mixed` value
  appears only: as the receiver of a method call or prop read (`Handle`), as
  the receiver of `.map` or `.length` (`Handles`), inside an argument of an
  SDK method call, as an argument of a named-function call, as the result of
  an inline arrow passed to `.map` (`ids.map((id) => macro.tasks.byId(id))` is
  `Handles(Task)`), or as the discarded value of an expression statement
  (`await macro.tasks.create(...);`). It is never bound by `const`/`let`/`for`/`catch`, never an
  operand of an operator (`?:`, `||` and `??` included), a template, or a
  builtin, never destructured, never the receiver of a data method, never
  returned from a named function or the program (nor a promise of one), and
  never inside a literal outside an SDK argument. *Why: a handle hidden inside data
  could be reached by a data method that shares its name with a handle method
  (`join` is both `Array.join` and `Channel.join`).*
- **T6. Aliasing.** A handle gets a name only as a parameter: of a named
  function (its kind at each call site is that argument's kind) or of an
  inline arrow passed to `.map` on `Handles(T)` (kind `Handle(T)`). The
  analyzer analyzes a named function's body once per distinct tuple of
  argument kinds; a function no call reaches is analyzed with every parameter
  `Data`. *Why: each name holds one known kind per analysis, and the call
  graph is a DAG (F2), so this terminates.*
- **T7. Promise.all.** `Promise.all(a)` takes an array literal whose elements
  are all promises, or `xs.map(arrow)` whose arrow returns a promise. It has
  kind `Promise(List)` where the list's kind is `Data` if every element
  settles to data, `Handles(T)` if every element settles to `Handle(T)`, and
  `Mixed` otherwise.
- **T8. SDK arguments.** An argument of an SDK call may contain data, handles,
  handle lists, and mixes, but no promise and no arrow. The analyzer still
  walks it: selectors inside it (`macro.users.byId(a)`) are calls and are
  reported. *Why: the SDK takes handles as arguments (`assignees: [user]`);
  passing one calls nothing the program can see, and the SDK's own requests
  are the runtime check's job.*
- **T9. Config soundness.** `"data"` in the config is a promise that the
  result holds no handle and no function anywhere inside it; a result that
  does is `"mixed"`, and a `Mixed` value can only be passed back to the SDK.
  Whoever generates the config from the SDK checks this with the type checker
  (the return type must be assignable to a JSON value type). The same holds for
  what the SDK throws (a `catch` binding is data), and no handle has a `then`
  member (`await` would call it). The analyzer
  refuses a config in which a method or prop name is banned (D1), a `returns`
  names an unknown handle type, `extends` cycles, a handle type redeclares a
  method or prop of an ancestor (a `{ "handle": "Document" }` result may be a
  `Task` at runtime, so an override would run code reported as
  `Document.<name>`), or the root is a builtin name. *Why: data methods (B2)
  share names with handle methods (`Array.join` and `Channel.join`), so a
  handle hidden in data could be reached by a data method; keeping handles out
  of data is what makes the name overlap harmless.*
- **T10. Report.** The analysis is the set of every method any call in the
  program can reach, branches and loops included (a call inside an `if`
  counts), named `namespace.path.method` for namespace methods and
  `Type.method` for handle methods, where `Type` is the type that declares the
  method (a `Task` calling `rename` inherited from `Document` reports
  `Document.rename`, with `Task` noted as the receiver). Selectors are
  reported too. *Why: the analysis may over-report, never under-report.*

## 4. Runtime contract

What the sandbox must do for these rules to mean what they say.

- **R1.** It runs the accepted text unchanged, as the body of an async
  function in an ES module (strict mode), wrapped exactly as
  `export default async function run(macro) {\n` + program + `\n}` and
  called with the SDK. The root is that parameter, never a property of
  `globalThis`, and the module has no other bindings than the realm's own
  builtins. *Why: the analysis assumed module parsing (no HTML comments) and
  that the root is the only way to the SDK, even for code that escapes;
  newlines stop a trailing `//` comment from eating the wrapper.*
- **R2.** Defense in depth, not relied on by the analysis: before the program
  runs, the sandbox removes `eval`, `Function` and the constructors reachable
  from function prototypes, and freezes the builtin prototypes. *Why: if a
  rule above has a hole, the hole still can't run code.*
- **R3.** The per-request permission check stays on. *Why: the SDK method an
  agent may call is checked again at the endpoints it uses.*

## 5. Examples

Accepted (and analyzable with the sample config, `config/sdk-slice.json`):

```js
// Create a task and mark another one done.
await macro.tasks.create({ name: "Write the spike", markdown: "Grammar first" });
await macro.tasks.byId("t-1").setStatus("done");
// -> tasks.create, tasks.byId, Task.setStatus
```

```js
// Aliasing inside a function: the only way to name a handle.
const finish = async (task, note) => {
  await task.setStatus("done");
  await task.comment(note);
};
for (const id of ["t-1", "t-2"]) {
  await finish(macro.tasks.byId(id), `closed ${id}`);
}
return "ok";
// -> tasks.byId, Task.setStatus, Document.comment
```

```js
// Lists of handles: map over them; ids are data.
const tasks = await macro.tasks.forPullRequest("https://github.com/o/r/pull/1");
// rejected: T5 (a list of handles can't be bound) -- see below for the right form
```

```js
// Lists of handles, accepted form: consume them in the chain.
const names = await Promise.all(
  (await macro.tasks.forPullRequest("https://github.com/o/r/pull/1")).map((t) => t.name()),
);
return names.join(", ");
// -> tasks.forPullRequest, Document.name
```

```js
// Fan out over ids.
const ids = ["d-1", "d-2"];
const texts = await Promise.all(ids.map((id) => macro.documents.byId(id).content()));
return texts.filter((t) => t.includes("TODO")).length;
// -> documents.byId, Document.content
```

```js
// Chain through an async method that returns a handle.
await (await macro.documents.byTeamSlug("roadmap")).rename("Roadmap 2027");
// -> documents.byTeamSlug, Document.rename
```

Rejected (with the rule):

| Program | Rule |
| --- | --- |
| `const t = macro.tasks; await t.create({ name: "x" });` | S6: a namespace is not a value |
| `const t = macro.tasks.byId("1"); await t.delete();` | T5: a handle bound by `const` |
| `const f = macro.tasks.create; await f({ name: "x" });` | S6: a method read without a call |
| `await macro.tasks["create"]({ name: "x" });` | S6: computed access on the root chain |
| `await macro.tasks.byId("1").then((t) => t.delete());` | D1: `then` is banned |
| `const k = "delete"; await macro.tasks.byId("1")[k]();` | D4: computed callee |
| `[].map.constructor("return macro")();` | S8: the result of a call is called (and D1: `constructor`) |
| `const x = {}; x["const" + "ructor"]["constructor"]("...")();` | S8: the result of a call is called (and D4) |
| `globalThis.macro.tasks.create({});` | S1: `globalThis` is not bound |
| `eval("macro.tasks.create({})");` | S1: `eval` is not bound |
| `macro.tasks.create({ name: "x" });` | T4: a promise not awaited |
| `const run = (f) => f(); run(() => macro.tasks.create({}));` | S8: a parameter is called (and F3: an arrow passed to a named function) |
| `const o = { t: macro.tasks.byId("1") }; await o.t.delete();` | T5: a handle in a literal outside an SDK argument |
| `class A {}` | grammar: `class` |
| `import x from "y";` | grammar: `import` |
| `function f() {}` | grammar: `function` |
| `const f = async (t) => t.delete(); await f("1");` | B2: `t` is data here, and `delete` is not a data method |
| `const f = () => f();` | F2/S3: no recursion; `f` used in its own initializer |
| `let x = 1; x.y = 2;` | S5: member assignment |
