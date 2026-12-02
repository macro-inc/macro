# The agent language

A small subset of JavaScript in which agents write programs against Macro's
hand-written SDK. Every accepted program is ordinary JavaScript and runs
unchanged in the sandbox. The point of the subset is that a static analysis
can list **every SDK method a program can call**, exactly, before it runs, so
a permission policy (method name -> allow | ask | deny) can be decided up
front. The per-request runtime check stays as the backstop.

Three layers, each enforced by one program in this directory:

| Layer | What it fixes | Needs a namespace config? | Enforced by |
| --- | --- | --- | --- |
| Grammar (section 2) | which syntax exists | no | `accept` |
| Static rules S, F, D, B (section 3) | names, scopes, functions, data, builtins | no | `accept` |
| Typing rules T (section 4) | what each value is: data, handle, promise; which method each call is | yes | `analyze` |

A program is **accepted** when it passes the grammar and the S/F/D/B rules. It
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
5. **Data is inert.** A data value is never called by program syntax, never
   passed as a callback, never stored on a prototype, and program-made objects
   carry no coercion or thenable hooks. That is why computed access (`x[k]`)
   on data is safe even if it reaches `constructor`: nothing can call what it
   returns.
6. **Parser.** We parse with acorn (a spec-conformant ECMAScript parser) and
   then accept only an allow-list of ESTree node types and fields (section 2's
   table). A hand-written parser would make the grammar and the parser one
   artifact, but would reimplement automatic semicolon insertion, template
   literals and Unicode identifiers, which is where parsers disagree with V8;
   acorn already agrees with V8 on them, and the allow-list is small enough to
   audit. Anything acorn produces that is not in the table is rejected, so
   new JavaScript syntax is rejected by default.

## 2. Grammar

EBNF (ISO 14977 style: `{ x }` is zero or more, `[ x ]` optional, `|`
alternatives). Terminals are ECMAScript tokens; the lexical grammar is
ECMAScript 2024's (identifiers, string and number literals, template
literals, comments, automatic semicolon insertion), except: no regular
expression literals, no BigInt literals, no private names, no hashbang, and no
HTML-like comments (the program is parsed as a module).

```ebnf
Program      = { Statement } ;

Statement    = FunctionDecl                      (* top level only: F1 *)
             | VarDecl
             | IfStmt
             | ForOfStmt
             | TryStmt
             | ReturnStmt
             | ThrowStmt
             | BreakStmt | ContinueStmt          (* inside for-of only: S7 *)
             | ExprStmt
             | Block ;

Block        = "{" { Statement } "}" ;

FunctionDecl = "const" Ident "=" [ "async" ] "(" [ Params ] ")" "=>" FnBody ";" ;
Params       = Ident { "," Ident } ;
FnBody       = Block | Expr ;

VarDecl      = ( "const" | "let" ) Pattern "=" Expr ";" ;
Pattern      = Ident
             | "{" PropPattern { "," PropPattern } "}"
             | "[" Ident { "," Ident } "]" ;
PropPattern  = PropName [ ":" Ident ] ;

IfStmt       = "if" "(" Expr ")" Block [ "else" ( Block | IfStmt ) ] ;
ForOfStmt    = "for" "(" "const" Pattern "of" Expr ")" Block ;
TryStmt      = "try" Block "catch" [ "(" Ident ")" ] Block ;
ReturnStmt   = "return" [ Expr ] ";" ;
ThrowStmt    = "throw" Expr ";" ;
BreakStmt    = "break" ";" ;
ContinueStmt = "continue" ";" ;

ExprStmt     = ( AwaitExpr | CallExpr | Assignment | Update ) ";" ;
Assignment   = Ident AssignOp Expr ;                    (* S5 *)
AssignOp     = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "??=" | "||=" | "&&=" ;
Update       = Ident ( "++" | "--" ) | ( "++" | "--" ) Ident ;

Expr         = Conditional ;
Conditional  = Binary [ "?" Expr ":" Expr ] ;
Binary       = Unary { BinaryOp Unary } ;   (* ECMAScript precedence and associativity *)
BinaryOp     = "??" | "||" | "&&"
             | "===" | "!==" | "<" | "<=" | ">" | ">="
             | "+" | "-" | "*" | "/" | "%" | "**" ;
Unary        = ( "!" | "-" | "+" | "typeof" ) Unary
             | AwaitExpr
             | Postfix ;
AwaitExpr    = "await" Unary ;

Postfix      = Primary { "." PropName | "?." PropName
                        | "[" Expr "]" | "?.[" Expr "]"
                        | Arguments } ;
CallExpr     = Postfix ;                     (* whose last step is Arguments *)
Arguments    = "(" [ Argument { "," Argument } ] ")" ;
Argument     = Expr | Arrow ;                (* arrows: F3 *)
Arrow        = [ "async" ] ( Ident | "(" [ Params ] ")" ) "=>" FnBody ;

Primary      = Literal
             | Ident
             | Template
             | ArrayLiteral
             | ObjectLiteral
             | "(" Expr ")"
             | "new" "Date" Arguments ;          (* B3 *)

Literal      = StringLiteral | NumericLiteral | "true" | "false" | "null" ;
Template     = "`" { TemplateChars | "${" Expr "}" } "`" ;     (* untagged only *)
ArrayLiteral = "[" [ Element { "," Element } ] "]" ;            (* no holes *)
Element      = Expr | "..." Expr ;
ObjectLiteral= "{" [ Property { "," Property } [ "," ] ] "}" ;
Property     = PropName ":" Expr | Ident | "..." Expr ;          (* D3 *)
PropName     = Ident | StringLiteral ;                           (* never computed *)
Ident        = IdentifierName - ReservedWord ;
```

Not in the grammar, so rejected: `var`, `function`, `class`, generators,
`this`, `super`, `new` (other than `new Date`), `import`/`export` in every
form, `import()`, `delete`, `void`, `in`, `instanceof`, `==`, `!=`, bitwise
and shift operators, the comma operator, tagged templates, regular
expressions, getters/setters/methods in object literals, computed keys,
spread in calls, default and rest parameters, destructured parameters,
`while`/`do`/C-style `for`/`for-in`/`for await`, `switch`, labels, `with`,
`debugger`, `finally`, optional calls (`f?.()`), sequence expressions, and
assignment to anything but a plain name.

### ESTree mapping (what the acceptor allows)

| Production | ESTree node (acorn, `sourceType: "module"`) |
| --- | --- |
| Program | `Program` (`allowReturnOutsideFunction`, `allowAwaitOutsideFunction`) |
| FunctionDecl | `VariableDeclaration` (`const`, one declarator) whose init is `ArrowFunctionExpression` |
| VarDecl | `VariableDeclaration` (`const`/`let`, exactly one declarator, init required) |
| Pattern | `Identifier`, `ObjectPattern` of `Property` (non-computed, value `Identifier`), `ArrayPattern` of `Identifier` (no holes) |
| IfStmt, ForOfStmt, TryStmt | `IfStmt`, `ForOfStatement` (`await: false`), `TryStatement` (no `finalizer`) |
| Return/Throw/Break/Continue | `ReturnStatement`, `ThrowStatement`, `BreakStatement`/`ContinueStatement` (no label) |
| ExprStmt | `ExpressionStatement` of `AwaitExpression`, `CallExpression`, `ChainExpression` of a call, `AssignmentExpression`, `UpdateExpression` |
| Block | `BlockStatement` |
| Conditional, Binary | `ConditionalExpression`, `BinaryExpression`, `LogicalExpression` (operators listed) |
| Unary, AwaitExpr | `UnaryExpression` (`!`, `-`, `+`, `typeof`), `AwaitExpression` |
| Postfix | `MemberExpression`, `CallExpression`, `ChainExpression` |
| Arrow | `ArrowFunctionExpression` (params all `Identifier`, not a generator) |
| Primary | `Literal` (string, number, boolean, null), `Identifier`, `TemplateLiteral`, `ArrayExpression`, `ObjectExpression`, `NewExpression` (`Date` only) |

## 3. Static rules (config-free; enforced by `accept`)

Each rule: the rule, then why.

### Names and scopes (S)

- **S1.** Every identifier reference resolves to a binding declared earlier
  in the text in an enclosing scope, or is the root name (`macro`), or is a
  builtin name in a position B1 allows. *Why: there are no ambient globals
  (`globalThis`, `eval`, `Function`, `fetch`, `Deno`, `require`,
  `arguments`, `Reflect`, `Proxy`...), so the root is the only way out of the
  program.*
- **S2.** No binding may reuse a name already in scope, the root name, or a
  builtin name (no shadowing). *Why: a name means one thing everywhere, so a
  reader and the analyzer resolve it the same way.*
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
- **S6.** The root name appears only as the head of a member chain (`macro.x`),
  never alone. *Why: `macro` itself is not a value (decision 1).*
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

### Builtins (B)

- **B1.** The builtins are called directly, as written, and never read,
  passed, or stored:
  `Promise.all`, `JSON.stringify`, `JSON.parse`, `Object.keys`,
  `Object.values`, `Object.entries`, `Array.isArray`, `Math.min`,
  `Math.max`, `Math.floor`, `Math.ceil`, `Math.round`, `Math.abs`,
  `String`, `Number`, `Boolean`, `Date.now`, and `new Date(...)`.
  *Why: a closed list we can audit; none of them reaches the SDK or calls a
  function argument except `JSON.parse`'s reviver, which is an inline arrow.*
- **B2.** Data methods, called on data with static names:
  - strings and arrays: `at`, `concat`, `includes`, `indexOf`, `slice`,
    `length` (a property, not a call);
  - strings: `split`, `trim`, `trimStart`, `trimEnd`, `toLowerCase`,
    `toUpperCase`, `startsWith`, `endsWith`, `replaceAll`, `padStart`,
    `padEnd`, `repeat`;
  - arrays: `join`, `push`, `flat`, `reverse`, and with an inline arrow
    callback: `map`, `filter`, `find`, `findIndex`, `some`, `every`,
    `flatMap`, `reduce`, `sort`, `forEach`;
  - dates: `toISOString`, `getTime`.

  A callback argument must be an inline arrow. *Why: these are the operations
  agent programs actually need; each calls nothing but its own arrow.*
- **B3.** `new` appears only as `new Date(...)`. *Why: the SDK takes dates;
  no other constructor is needed.*

## 4. Typing rules (config-dependent; enforced by `analyze`)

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
  `T` and gives `Data`. *Why: a handle's type is always known, so its method
  is too.*
- **T3. Call kinds.** A call of a method with `sync: true` has the kind its
  `returns` gives. A call of any other method has kind `Promise(k)`. A call
  of an `async` named function has kind `Promise(Data)`; of a non-async one,
  the kind of its body's result, which must be `Data` or `Promise(...)`.
- **T4. Await.** `await e` requires `e : Promise(k)` and gives `k`. A promise
  appears only as the operand of `await`, as an element of `Promise.all`'s
  argument, as an inline arrow's result (in `.map`), or as a function's return
  value. *Why: no promise floats; every call finishes before the program
  ends.*
- **T5. Handles are not data.** A `Handle`, `Handles`, or `Mixed` value
  appears only: as the receiver of a method call or prop read (`Handle`), as
  the receiver of `.map` or `.length` (`Handles`), inside an argument of an
  SDK method call, as an argument of a named-function call, or as an inline
  arrow's result. It is never bound by `const`/`let`/`for`/`catch`, never an
  operand of an operator, a template, or a builtin, never the receiver of a
  data method, never returned from a named function or the program, and never
  inside a literal outside an SDK argument. *Why: a handle hidden inside data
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
  (the return type must be assignable to a JSON value type). The analyzer
  refuses a config in which a method or prop name is banned (D1), a `returns`
  names an unknown handle type, or `extends` cycles. *Why: data methods (B2)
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

## 5. Runtime contract

What the sandbox must do for these rules to mean what they say.

- **R1.** It runs the accepted text unchanged, as the body of an async
  function in an ES module (strict mode), wrapped exactly as
  `export default await (async () => {\n` + program + `\n})();` and with no
  other bindings than the root and the realm's own builtins. *Why: the
  analysis assumed module parsing (no HTML comments) and that the root is the
  only way to the SDK; newlines stop a trailing `//` comment from eating the
  wrapper.*
- **R2.** Defense in depth, not relied on by the analysis: before the program
  runs, the sandbox removes `eval`, `Function` and the constructors reachable
  from function prototypes, and freezes the builtin prototypes. *Why: if a
  rule above has a hole, the hole still can't run code.*
- **R3.** The per-request permission check stays on. *Why: the SDK method an
  agent may call is checked again at the endpoints it uses.*

## 6. Examples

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
| `const t = macro.tasks; await t.create({ name: "x" });` | S6/T1: a namespace is not a value |
| `const t = macro.tasks.byId("1"); await t.delete();` | T5: a handle bound by `const` |
| `const f = macro.tasks.create; await f({ name: "x" });` | T1: a method read without a call |
| `await macro.tasks["create"]({ name: "x" });` | T1: computed access on the root chain |
| `await macro.tasks.byId("1").then((t) => t.delete());` | D1: `then` is banned |
| `const k = "delete"; await macro.tasks.byId("1")[k]();` | D4: computed callee |
| `[].map.constructor("return macro")();` | D1: `constructor` |
| `const x = {}; x["const" + "ructor"]["constructor"]("...")();` | D4: computed callee |
| `globalThis.macro.tasks.create({});` | S1: `globalThis` is not bound |
| `eval("macro.tasks.create({})");` | S1: `eval` is not bound |
| `macro.tasks.create({ name: "x" });` | T4: a promise not awaited |
| `const run = (f) => f(); run(() => macro.tasks.create({}));` | F3: an arrow passed to a user function; also a parameter called |
| `const o = { t: macro.tasks.byId("1") }; await o.t.delete();` | T5: a handle in a literal outside an SDK argument |
| `class A {}` | grammar: `class` |
| `import x from "y";` | grammar: `import` |
| `function f() {}` | grammar: `function` |
| `const f = async (t) => t.delete(); await f("1");` | T2/T5: `delete` is not a data method; `t` is `Data` here |
| `const f = () => f();` | F2/S3: no recursion; `f` used in its own initializer |
| `let x = 1; x.y = 2;` | S5: member assignment |
