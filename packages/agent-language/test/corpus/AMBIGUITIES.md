# Ambiguities in the spec

Places where GRAMMAR.md and RULES.md (as of the spike commit 037ee328d7) allow
more than one answer, contradict each other, or say nothing. For each one: the
corpus files it affects and the choice the corpus made. When there was a
choice, the corpus picked the most specific rule. Each one needs a spec
decision; if the decision differs from the corpus, change the files named.

## Rules that can't be the first error

1. **S7 never fires.** A `break`/`continue` outside a loop, or inside an arrow
   nested in a `for-of`, is an acorn early error ("Unsyntactic break"). Other
   loops and labels are `G`. So S7 is never the first error.
   Files: `reject/parse-break-outside-loop.js`,
   `reject/parse-continue-in-nested-arrow.js` (both `parse`).
2. **S2 can't fire inside one scope.** `let a = 1; let a = 2;`, duplicate arrow
   params, and `catch (e) { const e = 1; }` are acorn early errors, so they
   are `parse`. S2 only applies to shadowing across nested scopes, the root
   name, builtins and `undefined`. Files: `reject/parse-redeclaration.js`,
   `reject/parse-duplicate-params.js`.
3. **`await` in a non-async arrow** is a parse error in a module, not a rule
   violation. File: `reject/parse-await-in-sync-function.js`.

## Grammar text vs examples

4. **PropName excludes reserved words.** `PropName = Ident | StringLiteral`
   and `Ident = IdentifierName - ReservedWord`. Read literally, that makes
   `t.delete()` and `{ if: 1 }` `G`. But RULES.md's examples call `t.delete()`,
   and the config has `delete` methods. The corpus assumes PropName means
   IdentifierName after `.`/`?.` and as a key. Many analyze files use
   `.delete()`; no file has a reserved-word object key.
5. **Trailing comma in calls.** `Arguments` has no trailing comma, but the
   RULES.md example "Lists of handles, accepted form" has one. The corpus
   accepts it: `accept/handles-map-promise-all.js`,
   `accept/async-arrow-in-map.js`, and several analyze files.
6. **Typo in the ESTree table:** `IfStmt` should be `IfStatement`.
7. **`new Date` with no parentheses** gives the same ESTree as `new Date()`,
   but the grammar requires `Arguments`. No file tests it.
8. **Hashbang.** The lexical grammar excludes it, but the corpus format puts
   `// reject:` on line 1, so a leading `#!` can't be expressed. No file
   tests it.

## G or the more specific rule

9. The brief listed `new Foo`, getters, computed keys, default params and
   optional calls as `G`. GRAMMAR.md marks those productions with rule ids,
   and RULES.md states each one as a rule. The corpus uses the rule:
   - `new X` other than `Date` is B3 (`reject/b3-*`);
   - getters, setters, methods, computed keys and array holes are D3
     (`reject/d3-*`);
   - default, rest and destructured params are F4 (`reject/f4-*`);
   - optional calls are D4 (`reject/d4-optional-call.js`);
   - an arrow outside an argument (stored, returned, in a template, in a
     conditional) is F3, not G (`reject/f3-*`).
10. **`let f = () => 1;`**: F1 (a named function must be `const`) or F3 (an
    arrow is stored)? The corpus says F1: `reject/f1-let-function.js`.
11. **`{ __proto__: x }`**: D1 (banned key) or D3 (no `__proto__`)? The corpus
    says D1: `reject/d1-proto-key.js`, `reject/d1-proto-string-key.js`,
    `analyze/refuse-proto-key-in-sdk-arg.js`.
12. **Destructuring assignment `[a, b] = [b, a]`**: G (assignment to a
    non-name) or S5? The corpus says G:
    `reject/g-destructuring-assignment.js`.
13. **A builtin outside the B1 list** (`Math.random`, `Object.assign`,
    `Date.parse`, `Array.from`, `Promise.resolve`): B1, or S8 (the callee is
    none of the five kinds)? The corpus says B1: `reject/b1-*`.

## Two rules, one violation

14. **Use before declaration.** S1 says a binding must be "declared earlier in
    the text"; S3 says using it earlier is rejected. The corpus says S3:
    `reject/s3-*`.
15. **Calling a later-declared function** from a function body: F2 ("calls only
    functions declared before it") or S3? Recursion (`const f = (n) => f(n)`)
    is listed as "F2/S3" in RULES.md. The corpus says F2:
    `reject/f2-calls-later-function.js`, `reject/f2-recursion.js`.
16. **Assigning an undeclared name** (`total = 1`): S1 or S5? The corpus says
    S1: `reject/s1-undeclared-assignment.js`.
17. **IIFE `(() => 1)()`**: S8 (the callee is none of the five kinds) or F3
    (the arrow isn't a callback)? The call encloses the arrow, so the corpus
    says S8: `reject/s8-iife.js`, `analyze/refuse-iife.js`.
18. **A handle bound by `const`**: T5 ("never bound") and T6 ("a handle gets a
    name only as a parameter") both apply. The corpus says T5, as in RULES.md's
    table: every `analyze/refuse-handle*-bound*` file.
19. **A non-async named function returning a handle**: T3 ("must be Data or
    Promise") or T5 ("never returned from a named function")? The corpus says
    T5: `analyze/refuse-handle-returned-from-function.js`.
20. **Computed or optional access on a Handle, Handles or Mixed value**
    (`h?.delete()`, `h["id"]`, `(await forPullRequest(..))[0]`,
    `(await findSimilar(..))[0]`): D2 or T5? The corpus says D2:
    `analyze/refuse-optional-on-handle.js`,
    `analyze/refuse-computed-prop-on-handle.js`,
    `analyze/refuse-index-into-handles.js`,
    `analyze/refuse-index-into-mixed.js`.
21. **A handle method called on Data** (`const f = async (t) => t.delete();
    await f("1")`). RULES.md's table says "T2/T5". `t` is Data, and `delete`
    is not a data method. With the note that B2's data-dependent checks run in
    `analyze` under B2's id, the corpus says B2:
    `analyze/refuse-data-param-handle-method.js`,
    `analyze/refuse-data-arrow-param-handle-method.js`,
    `analyze/refuse-unused-function-handle-param.js`.
22. **`ids.map(macro.tasks.byId)`**: B2 (a callback must be an inline arrow,
    config-free) or T1 (a method read without a call)? The corpus says B2:
    `analyze/refuse-method-as-map-callback.js`.
23. **A namespace as a builtin argument or a spread** (`Object.keys(macro.tasks)`,
    `{ ...macro.tasks }`): T1 (a namespace read without a call) or T5? The
    corpus says T1: `analyze/refuse-namespace-to-builtin.js`,
    `analyze/refuse-namespace-spread.js`.

## RULES.md examples that disagree with the rules

24. `const f = macro.tasks.create; await f({ name: "x" });` is listed as T1,
    but `f(...)` calls a `const`, which is S8, and the acceptor reports that
    first. The corpus says S8 (`analyze/refuse-method-alias-called.js`) and
    tests the T1 part alone with no call
    (`analyze/refuse-method-read-without-call.js`).
25. `const t = macro.tasks; ...` is listed as "S6/T1". Under the new S6 text, a
    static chain with no call is fine for S6, so it is T1:
    `analyze/refuse-namespace-alias.js`.
26. `[].map.constructor("return macro")();` is listed as D1. The outer call
    also calls a call's result (S8, and it encloses the D1 site), and `[].map`
    reads a data method without calling it (item 29). Not used.
27. `x["const" + "ructor"]["constructor"]("...")();` is listed as D4. It also
    has S8 (the outer call) and D1 (`["constructor"]`). The corpus uses a
    version with only the D4 violation:
    `analyze/refuse-function-constructor-computed-callee.js`,
    `reject/d4-function-constructor-via-data.js`.
28. `const run = (f) => f(); run(() => ...)` is listed as F3, but S8 (`f()`)
    comes first in the text. The corpus drops the parameter call:
    `analyze/refuse-arrow-to-user-function.js`.

## Things the spec doesn't say

29. **Reading a data method without calling it** (`const m = [].map`,
    `"x".trim`). B1 bans reading builtins and F2 bans reading function names,
    but no rule covers data methods. It is harmless, since S8 stops the value
    from being called, but implementations may differ. No file tests it.
30. **Returning `Promise(Handle)` from a non-async named function.** T3 and T4
    allow it; T5 bans returning handles, not promises of handles. The corpus
    accepts it: `analyze/function-returns-promise-of-handle.js`. If that's
    unintended, the file should be `refuse: T5`.
31. **Discarding a handle.** T5 lists where a handle may appear and doesn't list
    "the value of an expression statement". Yet the first RULES.md example
    discards the `Task` from `await macro.tasks.create(...)`. The corpus
    allows discarded Handle, Handles and Mixed values (for example
    `analyze/deep-handle-chain.js`).
32. **Is `?:` an "operator" for T5?** The corpus says yes: a handle in either
    arm is T5 (`analyze/refuse-handle-in-ternary.js`), and so is one in `||`
    or `??`.
33. **Destructuring a handle.** The corpus says T5 when a method name is bound
    (`analyze/refuse-handle-object-destructured.js`). `const { id } = h`, which
    binds only a prop (data), is untested; the spec should say.
34. **Are props inherited through `extends`?** T2 says methods are. The corpus
    assumes props are too: `Task` has `id` from `Document`
    (`analyze/inherited-sync-method-and-prop.js`).
35. **T5 allows "an inline arrow's result" without limiting it to `.map`.** So
    `ids.filter((id) => macro.tasks.byId(id))` or a `sort` comparator that
    returns a handle (coerced through `valueOf`) is allowed as written. Also:
    what kind is `ids.map((id) => macro.tasks.byId(id))`? `Handles(Task)`? No
    file tests it.
36. **Top-level `return <promise>`.** T4 allows a promise as "a function's
    return value". Does the program count as a function (F5, R1)? No file
    tests it. Returning a handle from the program is T5
    (`analyze/refuse-handle-returned-from-program.js`).
37. **Unused functions are analyzed with every parameter Data (T6).** So an
    unused function that uses its parameter as a handle makes the whole
    program unanalyzable: `analyze/refuse-unused-function-handle-param.js`
    (B2). That follows the letter of T6, but it may surprise.
38. **`sort()` with no callback.** B2 lists `sort` "with an inline arrow
    callback". Is the callback required? No file tests it.
39. **`JSON.parse`'s reviver.** B1's "why" says the reviver is an inline arrow,
    but F3 allows arrows only as callbacks of B2 data methods or `.map` on
    handles. No file tests it.
40. **What is a "builtin name" for S2?** The corpus assumes the B1 heads
    (`Promise`, `JSON`, `Object`, `Array`, `Math`, `String`, `Number`,
    `Boolean`, `Date`) plus `undefined`. Is `const Reflect = 1` or
    `const Symbol = 1` allowed? No file tests it.
41. **"Already in scope" vs text order.** In
    `const f = () => { const y = 1; }; const y = 2;` the inner `y` comes first
    in the text, but in JavaScript it shadows the outer one. Is that S2? No
    file tests it. Sibling scopes reusing a name are accepted
    (`accept/blocks-and-sibling-scopes.js`).
42. **A catch binding is Data,** even when the thrown value is an SDK error
    object (`analyze/catch-binding-is-data.js`).
43. **`"use strict";`** parses as a directive. As an ExprStmt of a literal, the
    corpus calls it G (`reject/g-directive.js`).

## Order of errors

44. "The first error" needs an order, and the spec gives none. The corpus
    assumes source position, with the outer node first when two start at the
    same place, and acceptor errors before analyzer errors. These files have
    more than one violation, and the expected rule depends on that order:
    - `reject/d1-then-on-selector.js` and `analyze/refuse-then-on-selector.js`:
      D1 on `then`, then F3 for the arrow passed to it (RULES.md's example);
    - `reject/b1-stringify-replacer-arrow.js` and
      `analyze/refuse-stringify-replacer.js`: B1, then F3;
    - `reject/b2-replaceall-arrow.js`: B2, then F3;
    - `analyze/refuse-globalthis.js`: S1, then a floating promise;
    - `reject/s8-iife.js` and `analyze/refuse-iife.js`: see item 17.

## Not covered

45. T9 (config soundness) needs other configs; this corpus uses only
    `config/sdk-slice.json`. T3, T6 and T10 have no refuse file of their own:
    their violations are reported under T5 (items 18 and 19), and T10 is
    covered by every `calls` file.

## Resolutions (spec updated in GRAMMAR.md and RULES.md)

- 1-3: kept as `parse`; RULES.md section 2 now says which violations are
  JavaScript early errors.
- 4, 5, 6, 7: the grammar now uses `IdentifierName` after `.`/`?.` and for
  keys, allows a trailing comma in calls and arrays, allows `new Date` without
  parentheses, and the table typo is fixed.
- 9-13, 16-20, 32-35: the corpus choices stand; RULES.md now states them
  (D3 for getters/computed keys/holes, outer node first, T5 covers `?:`, `||`,
  `??`, destructuring and promises of handles returned from named functions,
  props are inherited, only a `.map` arrow may return a handle).
- 14, 15: implemented as S3 and F2 (a name declared later in the program).
- 21-25, 28: a root chain that doesn't end in a call is S6 in the acceptor
  (S6 now says "ends in a call"), so the namespace/method-as-value files expect
  S6; `ids.map(macro.tasks.byId)` is S6 too (the receiver is a name, so B2 is
  the analyzer's and S6 comes first).
- 26, 27: the RULES.md rows now say S8 (the outer call), with the inner rule in
  parentheses.
- 29, 38, 39, 40, 41: stated in RULES.md (reading a data method is allowed;
  `sort()` needs no callback; the reviver is an allowed arrow; the S2 builtin
  list; shadowing is checked in text order).
- 30: `refuse: T5` (renamed `analyze/refuse-function-returns-promise-of-handle.js`).
- 31: discarding a handle is allowed (T5).
- 36: the program's result must be data (T4).
- B2 with a named receiver (`o.hasOwnProperty`, `xs.splice`) is the
  analyzer's, so those two files moved from `reject/` to `analyze/`; the
  acceptor checks B2 only on receivers written as data (`"x".big()`).
- 45: `test/config.test.ts` covers T9 and a second config.
