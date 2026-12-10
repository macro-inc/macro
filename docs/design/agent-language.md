# The SDK program language: grammar, analysis and soundness

Status: design, not implemented. Audience: the engineers who will write the `nom`
parser, the Rust analyzer, the SDK kind-table generator and the test plan.

The language is the `sdk` argument of `executeCode({ module, sdk })`. It is a strict
subset of TypeScript in which a static analysis can list every SDK method a program
may call, keyed the way permission policies are keyed (`tasks.create`, `Task.rename`),
before the program runs. An accepted program runs unchanged as `main.ts` in Deno.

Words used throughout:

- **receiver**: a thing SDK members hang off: the root (`macro`), a namespace
  (`tasks`, `calendar.booking`), a class (`Task`), or a sub-object of a class
  (`Document.access`, `Document.canvas`, `CodeExecution.reviews`). Receiver names are
  the left half of policy keys, spelled as `packages/sdk-mcp` spells them today.
- **key**: `<receiver>.<member>`, such as `tasks.create` or `Task.rename`. A key is
  what a policy resolves to allow / ask / deny.
- **kind**: what the analyzer knows about a value: plain data, an SDK object of one of
  a set of receivers, a list of some kind, and so on (section 3.1).
- **table**: the generated description of the SDK the analyzer is configured with
  (section 5).

Contents: [1 Summary for agents](#1-the-language-as-told-to-an-agent) ·
[2 Grammar](#2-grammar) · [3 Analysis](#3-analysis) · [4 Decisions](#4-decisions) ·
[5 SDK kind table](#5-the-sdk-kind-table) · [6 Attack catalog](#6-attack-catalog) ·
[7 Error catalog](#7-error-catalog) · [8 Examples](#8-example-programs) ·
[9 Open questions](#9-open-questions)

---

## 1. The language, as told to an agent

This section is the draft of the agent-facing description. It is complete enough to
write programs from; everything after it is for implementers.

> **SDK programs.** Write ordinary TypeScript in this shape:
>
> ```typescript
> // One line saying what the program does.
> export async function main({ macro, session, execution, module }: CodeContext) {
>   const task = await macro.tasks.create({ name: 'Write the brief' });
>   return { data: { id: task.id, url: task.webUrl() } };
> }
> ```
>
> Before it runs, a checker lists every SDK method the program could call and applies
> the user's permissions, so it must be able to tell what every value is. Keep your
> usual habits: `const`/`let`, `await`, arrow functions and `function` declarations,
> `if`/`else`, `for…of`, `for await…of`, `for (let i…)`, `while`, `try`/`catch`,
> destructuring, spread, template strings, `?.`, `??`, regex literals,
> `.map`/`.filter`/`.find`/`.reduce`, `Promise.all`/`allSettled`, `Map`, `Set`,
> `Date`, `JSON`, `Math`, `Object.keys`/`values`/`entries`/`fromEntries`,
> `console.log`, type annotations, `as`, `!`. The rules:
>
> 1. **Four names come from outside:** `macro`, `session`, `execution`, `module`. No
>    imports, no `fetch`, no `globalThis`, no `new Macro(...)`, no token. SDK class
>    names (`Task`, `Document`, …) are already in scope as types.
> 2. **Call SDK methods by name, with a dot:** `macro.tasks.create(...)`,
>    `task.rename(...)`. Never `macro['tasks']`, never keep a method without calling
>    it (`const f = task.rename`), never `.call`/`.apply`/`.bind`.
> 3. **SDK objects are ordinary values:** keep them in variables, arrays and objects,
>    pass them to your own functions. A parameter that receives one needs its class as
>    its type: `async (task: Task, note: string) => …`. A parameter with no type, or a
>    data type, holds plain data only.
> 4. **A variable keeps one kind of value.** An array holds SDK objects or plain data,
>    not both. A `let` that starts empty and later holds a task is
>    `let found: Task | null = null`. Two classes in one variable need a union:
>    `let item: Task | Document`.
> 5. **Plain data is anything JSON-like.** Read it with fixed names (`item.title`,
>    `item['due-date']`) or numbers (`items[0]`, `items[i]`). For a key computed at run
>    time use a `Map` or `Object.entries`; reading `obj[key]` with a string key is
>    refused (writing `obj[key] = value` is fine). A field named like a built-in
>    method (`at`, `values`, `filter`, `sort`, `link`, …) must be wrapped when read:
>    `String(trigger.at)`.
> 6. **Libraries and heavy text work go in `module`**, which is unrestricted TypeScript
>    with no Macro access. Call its exports as `await module.render(args)`. Only JSON
>    data crosses: no SDK objects, no functions.
> 7. **Return `{ data }`** with plain data only: `task.id`, `await task.name()`,
>    `task.webUrl()`, never the task itself. Optional `reviews: [await review.reference()]`
>    and `images: [await canvas.render()]` (at most two).
> 8. **End every statement with `;`.**
> 9. **Not available:** classes, `this`, `new` (except `Date`, `Map`, `Set`, `Error`),
>    `function` expressions, generators, `switch`, labels, `var`, getters and setters,
>    functions stored in objects or passed to your own functions, tagged templates,
>    `delete`, `in`, bitwise operators, optional calls (`f?.()`).
>
> A refused program comes back with the line and column, what was found, why it is not
> allowed, and what to write instead. Fix that and resubmit; nothing has run.

---

## 2. Grammar

Notation is ECMAScript's (ECMA-262 §5.1): `::` for lexical productions, `:` for
syntactic ones, `opt` for optional symbols, `[no LineTerminator here]`,
`[lookahead ∉ {…}]`, and "one of". Every production below is a cut-down copy of the
ECMAScript 2024 production of the same name, or of the TypeScript production of the
same name (TypeScript language specification, appendix A; names such as
`TypeAnnotation`, `PrimaryType`, `TypeReference`). Each is followed by what was
removed and why. A symbol that does not appear here does not exist in the language.

Grammar parameters (`[In, Yield, Await, Return]`) are dropped: there is no `in`
operator and no generator, `return` is always inside a function, and where `await` may
appear is static rule S5.

Three rules hold for the whole grammar. They exist so that this parser, TypeScript's
parser and the Deno runtime read every accepted program identically (constraint 1).

- **G1. No automatic semicolon insertion.** Every production that ECMAScript ends with
  `;` needs the `;` written. A missing one is an error, never inserted. *Why: ASI is
  where hand-written parsers disagree with V8 (`a = b` newline `(c).d()` is one call
  in JavaScript). With G1 a statement boundary is always a token.* The parser may
  recover after a missing `;` to report all of them at once; the program is still
  rejected.
- **G2. Restricted productions are kept exactly.** Wherever ECMAScript or TypeScript
  says `[no LineTerminator here]` (after `return`, `throw`, `break`, `continue`,
  `async`; before `=>`, postfix `++`/`--`, postfix `!`, `as`), a line terminator there
  is an error. *Why: JavaScript would insert a `;` there; we do not insert, so we must
  not continue.*
- **G4. Angle-bracket ambiguity is refused.** Within one bracket level of an
  expression, a binary `<` may not be followed by a binary `>` unless an `&&`, `||` or
  `??` at that same level lies between them (E-ANGLE). `lo < x && x > hi` is fine;
  `a < b > c` and `f(a < b, c > d)` are not (parenthesize each comparison). *Why:
  after an expression, TypeScript tries to read `< … >` as type arguments, and takes
  that reading when the `>` is followed by `(`, a template, a line break or an
  operator: `f < T > (x)` is the call `f<T>(x)`, and `g(a < b, c > (d))` passes one
  argument. JavaScript reads comparisons. A type-argument list cannot contain `&&`,
  `||` or `??` at its top level, so with one of them in between both parsers read
  comparisons; every other shape is refused instead of re-implementing TypeScript's
  speculative parse. (`>=` and `>>` never close type arguments.)*

### 2.1 Lexical grammar

```
SourceCharacter ::
    any Unicode code point

InputElement ::
    WhiteSpace
    LineTerminator
    Comment
    Token

WhiteSpace ::
    <TAB>
    <SP>

LineTerminator ::
    <LF>
    <CR>
    <LS>
    <PS>

Comment ::
    MultiLineComment
    SingleLineComment

MultiLineComment ::
    /* MultiLineCommentChars opt */

SingleLineComment ::
    // SingleLineCommentChars opt

SingleLineCommentChar ::
    SourceCharacter but not LineTerminator

Token ::
    IdentifierName
    Punctuator
    NumericLiteral
    StringLiteral
    Template
    RegularExpressionLiteral
```

| Production | Removed from ECMAScript | Why |
| --- | --- | --- |
| `InputElement` | The four goal symbols (`InputElementDiv`, `…RegExp`, `…RegExpOrTemplateTail`, `…TemplateTail`) | The parser is scannerless: a `/` where a `PrimaryExpression` may start begins a regular expression, anywhere else it is division; a `}` closing a `${` resumes the template. No separate tokenizer state. |
| `WhiteSpace` | `<VT>`, `<FF>`, `<ZWNBSP>`, `<USP>` (every other Unicode space) | Characters a reader cannot see. Any code point above U+007E outside a comment, string, template or regular expression is an error (E-CHAR). |
| `LineTerminator` | nothing | `<LS>` (U+2028) and `<PS>` (U+2029) **must** end a `//` comment exactly as in JavaScript, or text after them would be live code we read as comment (attack A23). |
| `Comment` | `HashbangComment`, HTML-like comments (`<!--`, `-->`) | A module has neither. The character sequences `<!--` and `-->` are rejected outright. |

```
IdentifierName ::
    IdentifierStart
    IdentifierName IdentifierPart

IdentifierStart :: one of
    a-z A-Z $ _

IdentifierPart ::
    IdentifierStart
    DecimalDigit

ReservedWord :: one of
    await break case catch class const continue debugger default delete do else enum
    export extends false finally for function if import in instanceof new null return
    super switch this throw true try typeof var void while with yield
    let static implements interface package private protected public
```

| Production | Removed | Why |
| --- | --- | --- |
| `IdentifierStart`, `IdentifierPart` | `UnicodeIDStart`, `UnicodeIDContinue`, `\ UnicodeEscapeSequence`, `<ZWNJ>`, `<ZWJ>` | `\u0065val` and look-alike letters name things a reader cannot see. ASCII is a strict subset, so every identifier we accept is one TypeScript accepts. |
| `ReservedWord` | nothing; the strict-mode and module-only words (`let`, `static`, `await`, `yield`, …) are added | The program is a module, always strict. An `IdentifierName` after `.` or as an object key may be a reserved word (`task.delete()`), as in ECMAScript. |

```
Punctuator :: one of
    { } ( ) [ ] . ... ; , < > <= >= == != === !== + - * / % ** ++ -- ! && || ?? ? ?. :
    = += -= *= /= %= **= &&= ||= ??= => |

OptionalChainingPunctuator ::
    ?. [lookahead ∉ DecimalDigit]
```

Removed: `& ^ ~ << >> >>>` and their assignment forms (no bitwise operators; with no
`>>` token, `Promise<Array<Task>>` needs no rescanning). `|` exists only inside
`Type`. In a `Type`, `>` is matched as a single character even when `=` follows
(`const xs: Array<Task>= []`), as TypeScript rescans it.

```
NumericLiteral ::
    DecimalLiteral
    NonDecimalIntegerLiteral

DecimalLiteral ::
    DecimalIntegerLiteral . DecimalDigits opt ExponentPart opt
    . DecimalDigits ExponentPart opt
    DecimalIntegerLiteral ExponentPart opt

NonDecimalIntegerLiteral ::
    0x HexDigits
    0o OctalDigits
    0b BinaryDigits
```

Removed: `BigIntLiteralSuffix` (no BigInt), `LegacyOctalIntegerLiteral` and
`NonOctalDecimalIntegerLiteral` (strict-mode errors). `NumericLiteralSeparator` (`_`)
is kept as in ECMAScript. As in ECMAScript, the character after a `NumericLiteral`
must not be an `IdentifierStart` or `DecimalDigit`.

```
StringLiteral ::
    " DoubleStringCharacters opt "
    ' SingleStringCharacters opt '

DoubleStringCharacter ::
    SourceCharacter but not one of " or \ or <LF> or <CR>
    <LS>
    <PS>
    \ EscapeSequence
    LineContinuation

EscapeSequence ::
    CharacterEscapeSequence
    0 [lookahead ∉ DecimalDigit]
    HexEscapeSequence
    UnicodeEscapeSequence

Template ::
    NoSubstitutionTemplate
    TemplateHead

RegularExpressionLiteral ::
    / RegularExpressionBody / RegularExpressionFlags
```

`StringLiteral`: removed `LegacyOctalEscapeSequence` and `NonOctalDecimalEscapeSequence`
(strict-mode errors). `Template`, `TemplateHead`, `TemplateMiddle`, `TemplateTail`,
`TemplateCharacter`: unchanged; only the cooked value is ever used because templates
are never tagged. `RegularExpressionLiteral`, `RegularExpressionBody`,
`RegularExpressionClass`: unchanged; `RegularExpressionFlags` is cut to at most one
each of `d g i m s u v y`, not both `u` and `v`. The pattern is validated with an
ECMAScript regular-expression parser (the `regress` crate); a pattern it rejects is
E-REGEX.

### 2.2 Program

```
Module :
    ModuleBody

ModuleBody :
    ModuleItemList

ModuleItem :
    ExportDeclaration
    HoistableDeclaration
    LexicalDeclaration

ExportDeclaration :
    export AsyncFunctionDeclaration
```

| Production | Removed | Why |
| --- | --- | --- |
| `ModuleItem` | `ImportDeclaration`; `StatementListItem` is cut to its two declaration forms | No imports (constraint 5). No top-level statements: nothing runs before `main` except initializers of top-level `const`s, which are analyzed like any other. |
| `ExportDeclaration` | every form but `export` + an async function declaration | The host imports exactly `main`. **G5:** there is exactly one `ExportDeclaration`; its name is `main`; its `FormalParameters` is one `ObjectBindingPattern` whose properties are shorthand names from `macro`, `session`, `execution`, `module` (each at most once, those the run has), followed by `: CodeContext`. |

Top-level helper functions and constants may come before or after `main`.

### 2.3 Statements and declarations

```
Statement :
    BlockStatement
    EmptyStatement
    ExpressionStatement
    IfStatement
    IterationStatement
    ContinueStatement
    BreakStatement
    ReturnStatement
    ThrowStatement
    TryStatement

Declaration :
    HoistableDeclaration
    LexicalDeclaration

HoistableDeclaration :
    FunctionDeclaration
    AsyncFunctionDeclaration

BlockStatement :
    Block

Block :
    { StatementList opt }

StatementListItem :
    Statement
    Declaration

EmptyStatement :
    ;

ExpressionStatement :
    [lookahead ∉ { {, function, async [no LineTerminator here] function, class, let [ }]
    Expression ;

IfStatement :
    if ( Expression ) Statement else Statement
    if ( Expression ) Statement [lookahead ≠ else]

IterationStatement :
    while ( Expression ) Statement
    for ( LexicalDeclaration Expression opt ; Expression opt ) Statement
    for ( ForDeclaration of AssignmentExpression ) Statement
    for await ( ForDeclaration of AssignmentExpression ) Statement

ForDeclaration :
    LetOrConst ForBinding

ForBinding :
    BindingIdentifier
    BindingPattern

ContinueStatement :
    continue ;

BreakStatement :
    break ;

ReturnStatement :
    return ;
    return [no LineTerminator here] Expression ;

ThrowStatement :
    throw [no LineTerminator here] Expression ;

TryStatement :
    try Block Catch
    try Block Finally
    try Block Catch Finally

Catch :
    catch ( CatchParameter ) Block
    catch Block

Finally :
    finally Block

CatchParameter :
    BindingIdentifier TypeAnnotation opt
```

| Production | Removed | Why |
| --- | --- | --- |
| `Statement` | `VariableStatement`, `BreakableStatement`'s `SwitchStatement`, `WithStatement`, `LabelledStatement`, `DebuggerStatement` | `var` hoists and redeclares; `with` makes name lookup dynamic; labels and `switch` are left out to keep the language small (section 4, D19). |
| `Declaration` | `ClassDeclaration` | Classes bring `this`, prototypes, accessors and constructors: every hook the analysis has to exclude. |
| `HoistableDeclaration` | `GeneratorDeclaration`, `AsyncGeneratorDeclaration` | A generator is a second way to run code later; nothing an agent program needs. |
| `IterationStatement` | `do`-`while`; `for` with `var` or an expression initializer; `for`-`in`; `for`-`of` over a `LeftHandSideExpression` | `for`-`in` enumerates keys, including inherited ones, which only feeds dynamic key access. The others are rare; fewer forms. |
| `ContinueStatement`, `BreakStatement` | `LabelIdentifier` | No labels. |
| `CatchParameter` | `BindingPattern` | A caught value is of unknown shape (kind `Unknown`); destructuring it would read arbitrary properties. |

```
LexicalDeclaration :
    LetOrConst BindingList ;

LetOrConst :
    let
    const

BindingList :
    LexicalBinding
    BindingList , LexicalBinding

LexicalBinding :
    BindingIdentifier TypeAnnotation opt Initializer opt
    BindingPattern TypeAnnotation opt Initializer

BindingIdentifier :
    Identifier

Initializer :
    = AssignmentExpression

BindingPattern :
    ObjectBindingPattern
    ArrayBindingPattern

ObjectBindingPattern :
    { }
    { BindingRestProperty }
    { BindingPropertyList }
    { BindingPropertyList , BindingRestProperty opt }

ArrayBindingPattern :
    [ Elision opt BindingRestElement opt ]
    [ BindingElementList ]
    [ BindingElementList , Elision opt BindingRestElement opt ]

BindingProperty :
    SingleNameBinding
    LiteralPropertyName : BindingElement

BindingElement :
    SingleNameBinding
    BindingPattern Initializer opt

SingleNameBinding :
    BindingIdentifier Initializer opt

BindingRestProperty :
    ... BindingIdentifier

BindingRestElement :
    ... BindingIdentifier
```

`LexicalBinding` gains TypeScript's `TypeAnnotation`. `BindingProperty` loses
`ComputedPropertyName` (a destructuring key is a fixed name). `BindingRestElement`
loses the `... BindingPattern` form. `BindingIdentifier` loses `yield` and `await`.
Everything else is unchanged.

```
FunctionDeclaration :
    function BindingIdentifier ( FormalParameters ) TypeAnnotation opt { FunctionBody }

AsyncFunctionDeclaration :
    async [no LineTerminator here] function BindingIdentifier ( FormalParameters )
        TypeAnnotation opt { AsyncFunctionBody }

FormalParameters :
    [empty]
    FormalParameterList
    FormalParameterList ,

FormalParameterList :
    FormalParameter
    FormalParameterList , FormalParameter

FormalParameter :
    BindingIdentifier ? opt TypeAnnotation opt Initializer opt
    BindingPattern TypeAnnotation opt

FunctionBody :
    StatementList opt

ArrowFunction :
    ArrowParameters [no LineTerminator here] => ConciseBody

AsyncArrowFunction :
    async [no LineTerminator here] ArrowParameters [no LineTerminator here] => AsyncConciseBody

ArrowParameters :
    BindingIdentifier
    ( FormalParameters )

ConciseBody :
    [lookahead ≠ {] AssignmentExpression
    { FunctionBody }
```

| Production | Removed | Why |
| --- | --- | --- |
| `FunctionDeclaration` | the anonymous `export default` form; TypeScript's type parameters, overloads, `this` parameter | One way to declare a function. |
| `FormalParameters` | `FunctionRestParameter` | A parameter binds exactly the argument at its position, which is how its kind is checked (K-CALL). |
| `FormalParameter` | TypeScript accessibility modifiers; a pattern with an initializer | `?`, `TypeAnnotation` and a data initializer are TypeScript's and kept. |
| `ArrowFunction` | `CoverParenthesizedExpressionAndArrowParameterList` (the parser tries `ArrowParameters =>` first and backtracks); TypeScript's return-type annotation and type parameters on arrows | `c ? (x): T => y : z` is parsed differently by TypeScript depending on what follows. A function that needs a declared result type is written as a `FunctionDeclaration`. |
| `PrimaryExpression` (below) | `FunctionExpression`, `AsyncFunctionExpression`, both generator expressions, `ClassExpression` | Arrow functions cover callbacks; `function` expressions add `this` and a name scope. |

### 2.4 Expressions

```
Expression :
    AssignmentExpression

AssignmentExpression :
    ConditionalExpression
    ArrowFunction
    AsyncArrowFunction
    LeftHandSideExpression = AssignmentExpression
    LeftHandSideExpression AssignmentOperator AssignmentExpression
    LeftHandSideExpression &&= AssignmentExpression
    LeftHandSideExpression ||= AssignmentExpression
    LeftHandSideExpression ??= AssignmentExpression

AssignmentOperator :: one of
    *= /= %= += -= **=

ConditionalExpression :
    ShortCircuitExpression
    ShortCircuitExpression ? AssignmentExpression : AssignmentExpression

ShortCircuitExpression :
    LogicalORExpression
    CoalesceExpression

LogicalORExpression :
    LogicalANDExpression
    LogicalORExpression || LogicalANDExpression

LogicalANDExpression :
    EqualityExpression
    LogicalANDExpression && EqualityExpression

CoalesceExpression :
    CoalesceExpressionHead ?? EqualityExpression

CoalesceExpressionHead :
    CoalesceExpression
    EqualityExpression

EqualityExpression :
    RelationalExpression
    EqualityExpression == RelationalExpression
    EqualityExpression != RelationalExpression
    EqualityExpression === RelationalExpression
    EqualityExpression !== RelationalExpression

RelationalExpression :
    AdditiveExpression
    RelationalExpression < AdditiveExpression
    RelationalExpression > AdditiveExpression
    RelationalExpression <= AdditiveExpression
    RelationalExpression >= AdditiveExpression
    RelationalExpression instanceof IdentifierReference
    RelationalExpression [no LineTerminator here] as Type
    RelationalExpression [no LineTerminator here] as const

AdditiveExpression :
    MultiplicativeExpression
    AdditiveExpression + MultiplicativeExpression
    AdditiveExpression - MultiplicativeExpression

MultiplicativeExpression :
    ExponentiationExpression
    MultiplicativeExpression MultiplicativeOperator ExponentiationExpression

ExponentiationExpression :
    UnaryExpression
    UpdateExpression ** ExponentiationExpression

UnaryExpression :
    UpdateExpression
    typeof UnaryExpression
    + UnaryExpression
    - UnaryExpression
    ! UnaryExpression
    AwaitExpression

AwaitExpression :
    await UnaryExpression

UpdateExpression :
    LeftHandSideExpression
    LeftHandSideExpression [no LineTerminator here] ++
    LeftHandSideExpression [no LineTerminator here] --
    ++ UnaryExpression
    -- UnaryExpression
```

| Production | Removed | Why |
| --- | --- | --- |
| `Expression` | the comma operator | No use but obscuring. |
| `AssignmentExpression` | `YieldExpression`; destructuring assignment (`AssignmentPattern`); `<<=` `>>=` `>>>=` `&=` `^=` `\|=` | **G3:** an assignment or update expression may appear only as the whole expression of an `ExpressionStatement` or as the update clause of a `for`. It is never a sub-expression, so every write to a name is a statement the analyzer sees in order. Its target is a `let` name, or a member of a data value (K-ASSIGN). |
| `LogicalANDExpression`, `CoalesceExpression` | `BitwiseORExpression` and the two levels under it; the operand is `EqualityExpression` | No bitwise operators. |
| `RelationalExpression` | `ShiftExpression` (operand is `AdditiveExpression`); `in`; `PrivateIdentifier in`; `instanceof` any expression; TypeScript's `satisfies` and `<T>expr` | `instanceof` only as `e instanceof Error` (the right side is the name `Error`), the one place agents use it. `as` is TypeScript's `AsExpression`, at TypeScript's precedence. |
| `UnaryExpression` | `delete`, `void`, `~` | `delete` and `~` unused; `void` hides a floating promise. |

```
LeftHandSideExpression :
    NewExpression
    CallExpression
    OptionalExpression

NewExpression :
    MemberExpression

MemberExpression :
    PrimaryExpression
    MemberExpression [ Expression ]
    MemberExpression . IdentifierName
    MemberExpression [no LineTerminator here] !
    new IdentifierReference TypeArguments opt Arguments

CallExpression :
    MemberExpression Arguments
    CallExpression Arguments
    CallExpression [ Expression ]
    CallExpression . IdentifierName
    CallExpression [no LineTerminator here] !

OptionalExpression :
    MemberExpression OptionalChain
    CallExpression OptionalChain
    OptionalExpression OptionalChain

OptionalChain :
    ?. IdentifierName
    ?. [ Expression ]
    OptionalChain Arguments
    OptionalChain [ Expression ]
    OptionalChain . IdentifierName

Arguments :
    ( )
    ( ArgumentList )
    ( ArgumentList , )

ArgumentList :
    AssignmentExpression
    ... AssignmentExpression
    ArgumentList , AssignmentExpression
    ArgumentList , ... AssignmentExpression

PrimaryExpression :
    IdentifierReference
    Literal
    ArrayLiteral
    ObjectLiteral
    RegularExpressionLiteral
    TemplateLiteral
    ParenthesizedExpression

ParenthesizedExpression :
    ( Expression )

Literal :
    NullLiteral
    BooleanLiteral
    NumericLiteral
    StringLiteral

ArrayLiteral :
    [ ]
    [ ElementList ]
    [ ElementList , ]

ElementList :
    AssignmentExpression
    SpreadElement
    ElementList , AssignmentExpression
    ElementList , SpreadElement

SpreadElement :
    ... AssignmentExpression

ObjectLiteral :
    { }
    { PropertyDefinitionList }
    { PropertyDefinitionList , }

PropertyDefinition :
    IdentifierReference
    PropertyName : AssignmentExpression
    ... AssignmentExpression

PropertyName :
    LiteralPropertyName
    ComputedPropertyName

LiteralPropertyName :
    IdentifierName
    StringLiteral
    NumericLiteral

ComputedPropertyName :
    [ AssignmentExpression ]

TemplateLiteral :
    NoSubstitutionTemplate
    SubstitutionTemplate

SubstitutionTemplate :
    TemplateHead Expression TemplateSpans
```

| Production | Removed | Why |
| --- | --- | --- |
| `MemberExpression` | `MemberExpression TemplateLiteral` (tagged template), `SuperProperty`, `MetaProperty`, `. PrivateIdentifier`; `new` with any callee | A tagged template is a call that does not look like one. **G8:** `new` takes only the names `Date`, `Map`, `Set`, `Error`; `TypeArguments` are allowed there (`new Map<string, number>()`) and ignored. `!` is TypeScript's non-null assertion. |
| `CallExpression` | `CoverCallExpressionAndAsyncArrowHead` (written out), `SuperCall`, `ImportCall`, tagged templates, private names; TypeScript's `TypeArguments` on calls | `import()` loads code. Type arguments on calls are the other half of G4: with none in the language, `f<T>(x)` is always refused. |
| `OptionalChain` | `?. Arguments` (optional call), `?. TemplateLiteral`, private names | An optional call (`item.title?.()`) is how a program probes for a method; production guidance already forbids it. `task?.rename(x)` is kept. |
| `PrimaryExpression` | `this`, the function, class and generator expressions, `CoverParenthesizedExpressionAndArrowParameterList` | See 2.3. |
| `ArrayLiteral` | `Elision` | A hole is not `undefined` to every array method. |
| `PropertyDefinition` | `MethodDefinition` (methods, getters, setters), `CoverInitializedName` | An object the program makes holds values, never code (invariant I1). |

**G7. Banned property names.** These may not be written as a property name anywhere:
after `.` or `?.`, as a `LiteralPropertyName` (identifier or string) in an object
literal or binding pattern, or as a string literal inside `[ ]`:
`constructor`, `prototype`, `__proto__`, `__defineGetter__`, `__defineSetter__`,
`__lookupGetter__`, `__lookupSetter__`. *Why: they are the only named routes from a
value to the `Function` constructor, to a prototype object, or to an accessor.*

### 2.5 Types

Types are erased before the program runs. The analyzer reads them only as checked
claims about kinds (K-ANNOT); it never trusts one.

```
TypeAnnotation :
    : Type

Type :
    UnionType

UnionType :
    PrimaryType
    UnionType | PrimaryType

PrimaryType :
    ParenthesizedType
    PredefinedType
    TypeReference
    ObjectType
    ArrayType
    TupleType
    LiteralType

ParenthesizedType :
    ( Type )

PredefinedType :: one of
    any unknown number boolean string void null undefined never object

TypeReference :
    TypeName [no LineTerminator here] TypeArguments opt

TypeName :
    IdentifierReference

TypeArguments :
    < TypeArgumentList >

ArrayType :
    PrimaryType [no LineTerminator here] [ ]

TupleType :
    [ TupleElementTypes opt ]

ObjectType :
    { TypeBody opt }

TypeMember :
    PropertySignature

PropertySignature :
    LiteralPropertyName ? opt TypeAnnotation

LiteralType :
    StringLiteral
    NumericLiteral
    - NumericLiteral
    true
    false
```

Removed from TypeScript's `Type`: `FunctionType`, `ConstructorType`,
`IntersectionType`, `TypeQuery` (`typeof x`), `ThisType`, qualified names (`A.B`),
index, call, construct and method signatures, `readonly`, `keyof`, indexed access,
conditional, mapped and template-literal types, type predicates, a leading `|`, and
optional or rest tuple elements. *Why: a parameter never holds a function (D12), and
the rest is not needed to say "this is a Task", "a list of Tasks" or "plain data".*
`TypeBody` members are separated by `;` or `,`. There are no `type`, `interface`,
`enum`, `namespace` or `declare` declarations; the host makes SDK type names ambient.

### 2.6 Static rules checked with the grammar

These need no table. Violating one is a parse-time error with its own message.

- **G6. ECMAScript early errors.** The acceptor enforces the early errors that apply
  to this subset, so that an accepted program is syntactically valid TypeScript:
  a name declared twice in one scope, or a parameter redeclared by a `let`/`const` in
  the function's top block; duplicate parameter names; `const` without an initializer;
  `break`/`continue` outside a loop or crossing a function boundary; `await` outside
  an `async` function (S5); an invalid assignment target (anything but a name, or a
  non-optional member expression); `**` with a unary left operand; `??` mixed with
  `||` or `&&` without parentheses (already in the productions); invalid escapes;
  duplicate regular-expression flags; a `BindingIdentifier` that is a `ReservedWord`,
  `arguments` or `eval`.
- **S1. Names resolve statically.** Every `IdentifierReference` resolves to a
  declaration in an enclosing scope of the program, or to one of the built-in names
  in S2 used in one of its listed forms. Anything else is E-NAME. A `const` or `let`
  must be declared earlier in the text than every use of it, closures included; a
  function may be used before its declaration (K-FN-FWD). There is no
  `globalThis`, `window`, `self`, `Deno`, `process`, `fetch`, `eval`, `Function`,
  `Reflect`, `Proxy`, `Symbol`, `WebAssembly`, `setTimeout`, `require`.
- **S2. Built-in names and their forms.** A built-in name is not a value; it may appear
  only as written here.

  | Name | Forms |
  | --- | --- |
  | `undefined`, `NaN`, `Infinity` | as a value |
  | `Promise` | `Promise.all(e)`, `.allSettled(e)`, `.race(e)`, `.any(e)`, `.resolve(e)`, `.reject(e)` |
  | `JSON` | `JSON.stringify(e)`, `JSON.stringify(e, null, n)`, `JSON.parse(e)` |
  | `Object` | `Object.keys(e)`, `.values(e)`, `.entries(e)`, `.fromEntries(e)`, `.assign(e, …)`, `.hasOwn(e, k)` |
  | `Array` | `Array.isArray(e)`, `Array.from(e)`, `Array.from(e, arrow)`, `Array.of(…)` |
  | `Math` | `Math.f(…)` for `abs ceil floor round trunc sign min max pow sqrt cbrt log log2 log10 exp hypot random`; `Math.PI`, `Math.E` |
  | `Number` | `Number(e)`, `Number.isFinite/isInteger/isSafeInteger/isNaN/parseFloat/parseInt(…)`, `Number.MAX_SAFE_INTEGER`, `.MIN_SAFE_INTEGER`, `.EPSILON` |
  | `String`, `Boolean` | `String(e)`, `Boolean(e)` |
  | `parseInt`, `parseFloat`, `isNaN`, `isFinite`, `encodeURIComponent`, `decodeURIComponent`, `encodeURI`, `decodeURI` | called |
  | `Date` | `new Date(…)`, `Date.now()`, `Date.parse(e)`, `Date.UTC(…)` |
  | `Map`, `Set` | `new Map()`, `new Map(e)`, `new Set()`, `new Set(e)` |
  | `Error` | `new Error(e)`, `e instanceof Error` |
  | `console` | `console.log/info/debug/warn/error(…)` |
  | `String`, `Number`, `Boolean` | also as the callback argument of an array method: `.map(String)`, `.map(Number)`, `.filter(Boolean)` |

- **S3. Fixed names stay fixed.** No declaration may bind a built-in name from S2 or
  `main`, or a name already declared in the same scope. Otherwise scoping is
  JavaScript's block scoping, shadowing included: a top-level helper may name its own
  parameter `macro` (typed `Macro`). `module` cannot be passed, so only code inside
  `main` calls it.
- **S4. Writes.** Only a `let` binding is assigned. `const` bindings, parameters,
  function names, loop `const`s and catch parameters are never assigned.
- **S5. `await`** appears only directly inside an `async` function (a nested
  non-async arrow does not inherit it). `for await` likewise.

### 2.7 Parser notes

- Write it scannerless over `&str` with `nom` and `nom_locate`: one `ws` combinator
  skips `WhiteSpace`, `LineTerminator` and `Comment` and records whether it crossed a
  line terminator (for G2); every terminal is `token(p) = terminated(p, ws)`.
- Binary levels are a precedence-climbing loop over the productions above, not one
  function per level; the table of levels is the list of productions.
- Commit early: after a keyword (`if`, `for`, `const`, `return`, …) wrap the rest in
  `cut`, so an error inside is reported there instead of backtracking to "expected
  statement".
- **Refusal productions.** For each removed construct an agent is likely to write, the
  parser has a recognizer that matches its first tokens and returns the specific error
  (section 7): `import`, `class`, `var`, `switch`, `do`, `function` in expression
  position, `function*`, `this`, `new X` for other `X`, `delete`, `void`, `in`,
  `satisfies`, `<T>` at expression start, a template after an expression, `?.(`,
  `type`/`interface`/`enum`/`namespace`/`declare` at statement start, a decorator
  `@`, a bitwise operator, a `,` at expression level, `...` in parameters. Removed
  syntax therefore never produces "unexpected token".
- One error type: `{ code, span, found, why, write }` (section 7). The parser reports
  the first error, except missing semicolons (G1), which it collects.
- Conformance tests: every accepted corpus program is also parsed with TypeScript's
  parser (in CI, from the TypeScript side) and the two trees compared after erasing
  types; see section 3.6, P1.

---

## 3. Analysis

The analyzer runs after the parser on the same tree. It is a single pass in text
order that gives every expression a **kind**, checks each construct's rule, and
collects the **report**: the keys of every SDK member any call site in the text can
reach. It is flow-insensitive about reachability (a call inside `if (false)` counts,
an uncalled helper's calls count) and exact about values (a binding has one kind for
its whole life). When a rule cannot be satisfied the program is rejected; nothing is
guessed.

### 3.1 Kinds

| Kind | Run-time values it stands for (⟦κ⟧) |
| --- | --- |
| `Nil` | `null`, `undefined`. |
| `Data` | The set **D**: `null`, `undefined`, booleans, numbers, strings, and objects that are plain objects, arrays, `Date`, `RegExp`, `Map`, `Set`, `Error` or built-in iterators over these, whose own properties are data properties holding D values and whose prototype is a built-in prototype, a D object or `null`. No SDK object, no function, no accessor anywhere inside. |
| `Num` | A number (or `null`/`undefined`). A sub-kind of `Data`, tracked only so that `x[i]` is known to be an index. |
| `Raw` | D, or a built-in method function (what `"abc".at` or `row.values` evaluates to when the name is also a built-in method). Usable only where it is immediately turned into a primitive. |
| `Obj(S)`, S a non-empty set of receivers | `null`, `undefined`, or an SDK object whose receiver is in S. The root, namespaces and sub-objects are receivers too: `macro : Obj({macro})`, `macro.tasks : Obj({tasks})`, `doc.access : Obj({Document.access})`. |
| `List(κ)`, κ not data | `null`, `undefined`, or a built-in sequence (an `Array`, or a built-in iterator) whose elements are in ⟦κ⟧ and which has no own properties besides its elements and `length`. A list of data is just `Data`. |
| `Tuple(κ₁…κₙ)`, not all data | As `List`, with position *i* in ⟦κᵢ⟧. Comes from array literals and `Promise.all`; immutable for the analyzer. |
| `Record{f₁:κ₁…}`, each κᵢ not data | `null`, `undefined`, or a plain object whose field fᵢ is in ⟦κᵢ⟧ and whose other own properties are in D. An object of data is just `Data`. |
| `Promise(κ)` | `null`, `undefined`, or a native promise that fulfills with a value in ⟦κ⟧. |
| `Stream(κ)` | An SDK async iterable yielding values in ⟦κ⟧ (what `search`, `recent`, `inbox` return). |
| `Unknown` | A caught value: an `Error` thrown by the SDK, a built-in or the module bridge, or a D value the program threw. |
| `Opaque` | A value the table could not describe (bytes, a `Blob`, a mixed union). It can be passed back to the SDK or dropped, nothing else. |
| `Empty` | The literal `[]` before anything says what it holds. |

Three things are not values and have no kind: a **function** (a named function or an
arrow), the **module** (`module`), and a **built-in name** (S2). Each may appear only
in the positions its rule names.

"Data-like" below means `Nil`, `Num`, `Data` or `Empty`.

**Order (κ₁ ⊑ κ₂, "fits").** `Nil ⊑ κ` for every κ. `Num ⊑ Data ⊑ Raw`.
`Empty ⊑ Data`; `Empty ⊑ List(κ)`. `Obj(S) ⊑ Obj(T)` when S ⊆ T.
`Promise(a) ⊑ Promise(b)` when `a ⊑ b`. For `List`, `Tuple`, `Record` and `Stream`:
only when the two kinds are **equal**. Nothing else. In particular `Data ⋢ Obj(S)` and
`Data ⋢ List(κ)`: a value is data or it is not.

*Why containers are invariant:* an array is shared by every name that holds it. If
`tasks : List(Obj({Task}))` could be viewed as `List(Obj({Task, Channel}))`, a push of
a `Channel` through the wider view would make `tasks[0].delete()` call
`Channel.delete` while reporting `Task.delete` (attack A27).

**Join (κ₁ ⊔ κ₂)** is the least kind both fit, when one exists: equal kinds join to
themselves; `Nil ⊔ κ = κ`; `Num ⊔ Data = Data`; `Obj(S) ⊔ Obj(T) = Obj(S ∪ T)`;
`Promise(a) ⊔ Promise(b) = Promise(a ⊔ b)`; `Empty ⊔ List(κ) = List(κ)`. Otherwise the
join does not exist and the construct that needed it is rejected (E-MIXED). This is
the whole treatment of unions: **a union of SDK classes is a set of receivers; a
union of an SDK object with data, or of two container shapes, is refused.**

**Fresh literals.** An array or object literal written directly where a kind κ is
expected (an annotated declaration, an argument to a user function, a `push`) is
checked element by element against κ (nested literals likewise; any part that is
not a literal must fit by ⊑) and takes kind κ. It is a new object, so the
invariance rule does not apply to it: `const all: (Task | Document)[] = [...tasks, ...docs];`
is accepted, `const all: (Task | Document)[] = tasks;` is not.

### 3.2 Reading the table

For a receiver `C` and a member name `m`, the table (section 5) answers
`lookup(C, m)`, one of:

- `call { returns: κ, request: bool, hint }`: a method, or a property holding a
  function (a lazy field such as `Document.name`);
- `prop { kind: κ, request: bool, hint }`: a property or getter read without a call
  (`doc.id`, `macro.tasks`, `doc.access`, the request-making getter
  `PropertyDefinition.displayName`);
- `hidden`: it exists at run time and must not be used (`_client`, `client`, `detail`,
  `fetch`, `toJSON`, `events`, `requestedAs`, every private, protected and
  underscore-prefixed member);
- `absent`: an instance of `C` has no such property.

The key of a member is `C.m`.

### 3.3 Rules

Each rule: the construct, what must hold, its kind, and what it adds to the report.
On entering a scope the analyzer first collects the names it declares and the
signatures of its functions (parameter annotations, `async`, declared result type);
then it analyzes the statements in order.
`Γ` is the scope: a map from names to kinds (or to "function", "module", "built-in").

#### Names and bindings

| Rule | Construct | Requires | Kind / effect |
| --- | --- | --- | --- |
| K-NAME | `x` | `x` in Γ with a kind (S1). A function, module or built-in name outside its own rule is E-NOTVALUE. | Γ(x). |
| K-CTX | `main({ macro, session, execution, module })` | G5. `session`/`execution`/`module` only when the run has them. | `macro : Obj({macro})`, `session : Obj({AgentSession})`, `execution : Obj({CodeExecution})`, `module` is the module. Nothing else of `CodeContext` (`token`, `hosts`, `webAppUrl`, `sessionId`, `executionId`) can be named. |
| K-BIND | `const x = e;` / `let x = e;` | `e : κ`. A `Raw` initializer is allowed only for `const`, and that name is then usable only as K-RAW allows. | `x : κ`, fixed. If κ is `Empty` or `Nil`, `x` is **pending** (below). A `let` initialized with `Num` is `Num` only if every write to it in its scope is `++`, `--`, `+= n` or `-= n` with a numeric literal `n` (a syntactic pre-scan); otherwise `Data`. |
| K-BIND-T | `const x: T = e;` / `let x: T = e;` / `let x: T;` | `e : κ`, `κ ⊑ ⟦T⟧` (K-ANNOT); a fresh literal is checked against ⟦T⟧. | `x : ⟦T⟧`. The annotation can name the kind of an empty or `null` start; it cannot make an SDK object data or widen a shared list. |
| K-PENDING | a pending `x` | | Its kind is fixed by its first occurrence in text order that is not `x.length`, an operand of `===`/`!==`/`==`/`!=`, `typeof x` or `!x`: `x = e` fixes it to the kind of `e` (still pending if `Nil`); `x.push(e…)` fixes an `Empty` to `List(κ)` for the join κ of the arguments, or `Data` if they are data-like; passing it where κ′ is expected fixes it to κ′; any other occurrence fixes it to `Data`. Once fixed it never changes; a later write that does not fit is E-KIND with both locations. |
| K-ASSIGN | `x = e;` `x += e;` `x++;` … | `x` is a `let` (S4), `e : κ`, `κ ⊑ Γ(x)`. Compound operators need data-like operands. | Statement only (G3). |
| K-ASSIGN-M | `a.p = e;` `a[k] = e;` | `a : Data` and `e` data-like (any key `k` that is data-like, a banned literal excluded by G7); or `a : List(κ)`, `k : Num`, `e ⊑ κ`; or `a : Record{…}`, `p` a listed field, `e ⊑` its kind, or `p` unlisted and `e` data-like. | No member of an SDK object, a tuple, a built-in, the module or a function is ever assigned. |
| K-DESTRUCT | `const { a, b: c, ...r } = e;` `const [x, y, ...z] = e;` | Each property is the member read `e.a` (K-MEMBER, K-SDKPROP); each element is `e[i]` with a numeric literal; defaults are data-like and make the binding `Data`. A property read that is `Raw` gives a `Raw` name, `const` only (K-RAW). A rest property needs `e` to be `Data` or a `Record` (its kind minus the named fields); a rest element gives the list kind. | As the reads. |

#### Literals

| Rule | Construct | Kind |
| --- | --- | --- |
| K-LIT | `null`, `undefined` → `Nil`; numbers, `NaN`, `Infinity` → `Num`; strings, booleans, regular expressions → `Data`. | |
| K-TEMPLATE | `` `…${e}…` `` | Each `e` is data-like or `Raw`. `Data`. |
| K-ARRAY | `[e₁, …, ...s, …]` | Each element and each spread source (`Data`, `Empty`, `List`, `Tuple`) contributes its element kinds. Elements may be data-like, `Obj`, `List`, `Tuple`, `Record`, `Promise`. All data-like → `Data` (`[]` → `Empty`). No spread and kinds not all equal → `Tuple(κ₁…κₙ)`. Otherwise → `List(κ)` with κ the join of the elements, which must exist. |
| K-OBJECT | `{ a: e, b, [k]: e, ...s }` | Values may be data-like, `Obj`, `List`, `Tuple`, `Record`, `Promise`. A computed key and its value are both data-like. A spread source is `Data` or a `Record` (never an SDK object: K-NOSPREAD). All values data-like → `Data`; otherwise `Record` of the non-data fields. |
| K-NOFN | an arrow function | Appears only as the initializer of a `const x = …` declaration with a plain name, or in a callback position of K-DATACALL, K-LISTCALL, K-THEN or `Array.from`. Anywhere else (an object or array element, an argument to an SDK, module or user function, a `return`, an immediately-invoked call) is E-FN. |

#### Member access

`e.p` and `e?.p` follow the same rule; so does `e["p"]` with a string literal, which
is read as `e.p`.

| Rule | Receiver kind of `e` | `e.p`, not called |
| --- | --- | --- |
| K-SDKPROP | `Obj(S)` | Let each `C ∈ S` answer `lookup(C, p)`. Any `hidden` → E-HIDDEN. Any `call` → E-UNCALLED (a method is called where it is named, never stored). All `absent` → E-NOMEMBER, listing the members `C` has. Otherwise the kind is the join of the `prop` kinds (it must exist), and every `prop` with `request: true` adds its key to the report. A string-literal or computed index on an `Obj` is E-INDEX. |
| K-MEMBER | `Data`, `Num` | `p` in **MethodNames** (the names of function-valued properties of the built-in data prototypes, generated from the pinned Deno; `at`, `values`, `filter`, `link`, `toString`, …) → `Raw`. Otherwise `Data`. (`length`, `size`, `message`, `name` are not method names.) |
| | `Record{…}` | `p` a listed field → its kind; `p` in MethodNames → `Raw`; otherwise `Data`. |
| | `List(κ)`, `Tuple(…)` | `length` → `Num`. Anything else → E-NOMEMBER. |
| | `Unknown` | `message`, `name`, `stack`, and the table's `errorFields` (`status`, `data`) → `Data`. Anything else → E-UNKNOWN. |
| | `Promise`, `Stream`, `Opaque`, `Raw`, `Nil`, a function, the module, a built-in | E-NOMEMBER (for a promise: "await it first"). |
| K-RAW | a `Raw` expression | May appear only as: the argument of `String(…)`, `Number(…)`, `Boolean(…)` or `JSON.stringify(…)`; a template substitution; an operand of `typeof`, `!`, a comparison or an arithmetic operator; the test of `if`, `while`, `for` or `?:`; the initializer of a `const`. Anywhere else is E-RAW. |
| K-INDEX | `e[k]`, `e?.[k]` | `k : Num`: `Data` → `Data`; `List(κ)` → κ; `Tuple` with a numeric literal → that position, otherwise the join of its positions. `k` a string literal: as `e.p`. Any other `k` → E-KEY (use a `Map`, `Object.entries`, or `Number(k)` for an index). `e` of any other kind → E-INDEX. |

#### Calls

A call's callee is exactly one of the forms below. Any other callee (a parenthesized
expression, an index, the result of a call, a data value) is E-CALLEE.

| Rule | Form | Requires | Kind | Report |
| --- | --- | --- | --- | --- |
| K-SDKCALL | `e.m(args)`, `e?.m(args)`, `e : Obj(S)` | Each `C ∈ S` answers `lookup(C, m)`. Any `hidden` → E-HIDDEN. Any `prop` → E-NOTCALLABLE. All `absent` → E-NOMEMBER. Each argument is data-like, `Obj`, `List`, `Tuple`, `Record` or `Opaque` (spread of a data or list value allowed); never a function, a promise, a stream, `Unknown`, `Raw` or the module (E-SDKARG). | The join of `returns` over the `C` that have a `call` (it must exist, else E-MIXED). | The key `C.m` of every such `C` whose `request` is true. Those with `request: false` (selectors, `webUrl`, `toMention`) are listed as free. |
| K-MODULE | `module.f(args)` | `f` is not banned (G7) and not `then`. Every argument is data-like (a spread of data included). `module` appears in no other form. | `Promise(Data)` | `f` is listed under `module`; no permission. |
| K-CALL | `f(args)`, `f` a function name | At most as many arguments as parameters, no spread. Argument *i* fits parameter *i*'s kind (a fresh literal is checked against it). | The function's result kind (K-FN). | Nothing: the body's calls are already in the report. |
| K-BUILTIN | an S2 form | See the built-in table below. | | |
| K-DATACALL | `e.m(args)`, `e` data-like | `m` is an allowed data method (table below); arguments data-like, callbacks only where listed. | See table. | |
| K-LISTCALL | `e.m(args)`, `e : List(κ)` or `Tuple` | `m` is a list method (table below). | See table. | |
| K-THEN | `e.then(f)`, `e.then(f, g)`, `e.catch(g)`, `e.finally(h)`, `e : Promise(κ)` | `f` is a callback taking κ; `g` takes `Unknown`; `h` takes nothing. | `Promise(κ′)`: κ′ is `f`'s result with one `Promise` removed, joined with `g`'s; `finally` keeps κ. | |

**Built-ins (K-BUILTIN).** Arguments are data-like unless stated.

| Form | Arguments | Kind |
| --- | --- | --- |
| `Promise.all(e)` | `Tuple(κ₁…)` → `Promise(Tuple(κ₁′…))`; `List(κ)` → `Promise(List(κ′))` (or `Promise(Data)` when κ′ is data); data-like → `Promise(Data)`. κ′ is κ with one `Promise` removed. | |
| `Promise.allSettled(e)` | as `all` | each element becomes `Record{ value: κ′, reason: Unknown }` (`value` omitted from the record when κ′ is data) |
| `Promise.race(e)`, `Promise.any(e)` | as `all` | `Promise(κ)` for the join of the κ′ |
| `Promise.resolve(e)` / `Promise.reject(e)` | any value kind / data-like or `Unknown` | `Promise(κ′)` / `Promise(Nil)` |
| `JSON.stringify(e)`, `JSON.stringify(e, null, n)` | data-like or `Raw` | `Data` |
| `JSON.parse(e)` | | `Data` |
| `Object.keys/values/entries/fromEntries(e)`, `Object.assign(e, …)`, `Object.hasOwn(e, k)` | | `Data` |
| `Array.isArray(e)`, `Boolean(e)` | any value kind | `Data` |
| `Array.from(e)` | data-like → `Data`; `List`/`Tuple` → a fresh `List` | |
| `Array.from(e, f)` | `e` data-like; `f` a callback `(Data, Num)` | `Data`, or `List(κ)` for a non-data result κ |
| `Array.of(…)` | as the array literal | |
| `String(e)` | data-like, `Raw` or `Unknown` | `Data` |
| `Number(e)` | data-like or `Raw` | `Num` |
| `Math.f(…)`, `Math.PI`, `Number.x`, `parseInt`, `parseFloat`, `Date.now()`, `Date.parse`, `Date.UTC` | | `Num` (`Number.isX`, `isNaN`, `isFinite`: `Data`) |
| `encodeURIComponent` and its three siblings | | `Data` |
| `new Date(…)`, `new Map()`, `new Map(e)`, `new Set()`, `new Set(e)`, `new Error(e)` | | `Data` |
| `e instanceof Error` | `e` is `Unknown` or data-like | `Data` |
| `console.log(…)` and its four siblings | data-like, `Raw` or `Unknown` | `Nil` |

**Data methods (K-DATACALL).** The receiver is data-like. A callback is an arrow, a
function name, or (for `map`/`filter` only) `String`, `Number`, `Boolean`.

| Methods | Callback receives | Kind |
| --- | --- | --- |
| `at charAt charCodeAt codePointAt concat endsWith includes join localeCompare match matchAll normalize padEnd padStart repeat search slice split startsWith substring toLowerCase toUpperCase toLocaleLowerCase toLocaleUpperCase trim trimStart trimEnd toString toLocaleString toFixed toPrecision flat fill pop shift reverse toReversed toSpliced with splice keys values entries get set has delete clear add test exec toISOString toJSON toDateString toUTCString toLocaleDateString toLocaleTimeString`, and `Date`'s `get…`/`set…` methods | none | `Data` |
| `indexOf lastIndexOf push unshift` | none | `Num` |
| `map flatMap` | `(Data, Num, Data)` | `Data` if the callback's result is data-like; `List(κ)` for a non-data result κ (for `flatMap`, the element kind of the returned list) |
| `filter find findLast some every` | `(Data, Num, Data)` | `Data` |
| `findIndex findLastIndex` | `(Data, Num, Data)` | `Num` |
| `forEach` | `(Data, Data, Data)` (a `Map` passes its key second) | `Nil` |
| `reduce reduceRight` with initial value `i : κ` | `(κ, Data, Num, Data)`, result must fit κ | κ (`Data` when `i` is data-like or absent) |
| `sort toSorted` | optional `(Data, Data)` | `Data` |
| `replace replaceAll` | second argument data-like, or a callback receiving only `Data` | `Data` |

Calling any other name on data is E-NODATAMETHOD. `x.length` and `m.size` are reads
(K-MEMBER), giving `Data`.

**List methods (K-LISTCALL).** The receiver is `List(κ)`; a `Tuple` is read as
`List` of the join of its positions (which must exist) and allows only the
non-mutating rows.

| Methods | Requires | Kind |
| --- | --- | --- |
| `map(f)` | `f : (κ, Num, List(κ))` | a fresh `List` of `f`'s result kind, or `Data` if that is data-like |
| `flatMap(f)` | as `map` | the element kind of what `f` returns |
| `filter(f)`, `slice(…)`, `toSorted(f)`, `toReversed()`, `concat(…)` | `f` as `map` (`toSorted`: `(κ, κ)`); `concat` arguments are `List(κ)` or fit κ | a fresh `List(κ)` |
| `find(f)`, `findLast(f)`, `at(i)`, `pop()`, `shift()` | | κ |
| `some(f)`, `every(f)`, `includes(x)` | | `Data` |
| `findIndex(f)`, `findLastIndex(f)`, `indexOf(x)`, `lastIndexOf(x)` | | `Num` |
| `forEach(f)` | | `Nil` |
| `reduce(f, i)`, `reduceRight(f, i)` | `i : κₐ`; `f : (κₐ, κ, Num, List(κ))`, result fits κₐ | κₐ |
| `push(…)`, `unshift(…)` | every argument fits κ | `Num` |
| `splice(i, n, …)` | inserted values fit κ | a fresh `List(κ)` |
| `sort(f)`, `reverse()` | `f : (κ, κ)` | `List(κ)` (the same array) |
| `entries()` | | `List(Tuple(Num, κ))` |
| `flat()` | κ is `List(κ′)` | a fresh `List(κ′)` |

`filter(Boolean)` is allowed on any list. `join`, `toString` and anything else on a
list of non-data is E-NOMEMBER (they would coerce SDK objects to strings).

**Callbacks (K-CALLBACK).** A callback position supplies kinds for the arguments the
built-in passes, as in the tables. An inline arrow's parameters take those kinds; if
it annotates one, the supplied kind must fit the annotation. A named function used as
a callback must accept every supplied argument: each supplied kind fits the
corresponding parameter, including the third (the list itself) when the function
declares one. Parameters beyond those supplied are `Nil`.

#### Functions

| Rule | Construct | Kind / effect |
| --- | --- | --- |
| K-FN | `function f(p…) { … }`, `async function …`, `const f = (p…) => …;` | `f` is a function: not a value (K-NAME). Parameter kinds: ⟦T⟧ for an annotated parameter; the kind of a data initializer; otherwise `Data`. The body is analyzed once, where it is written, with those kinds. Result kind: the join of its `return` expressions (`Nil` if none), wrapped in `Promise` if `async` (a returned promise is not wrapped twice). With a declared result type, every return must fit it and the result is the declared kind. |
| K-FN-FWD | a call to `f` before its body has been analyzed (a later declaration, or recursion) | Uses `f`'s declared result type if it has one; otherwise assumes `Data` (`Promise(Data)` if `async`), and when the body is analyzed its result must be data-like (E-RETURNTYPE: "add a result type"). |
| K-ANNOT | ⟦T⟧ for a type `T` | A name in the table's `types` (an SDK class `Task` → `Obj({Task})`, **exactly** that class; `Macro` → `Obj({macro})`; a named shape such as `SimilarTask` → its record) → that kind. `T[]`, `Array<T>`, `ReadonlyArray<T>` → `List(⟦T⟧)`. `[A, B]` → `Tuple`. `A \| B` → ⟦A⟧ ⊔ ⟦B⟧ (must exist: `Task \| Document`, `Task \| null`; `Task \| string` is E-MIXED). `Promise<T>` → `Promise(⟦T⟧)`. `AsyncIterable<T>`, `AsyncGenerator<T>` → `Stream(⟦T⟧)`. `{ a: A; b?: B }` → `Record`. `null`, `undefined`, `void` → `Nil`. Everything else, including `any`, `unknown`, primitives, literal types, `Record<…>`, `Map<…>`, `Date` and any name not in the table → `Data`. A list, tuple or record whose parts are all data is `Data`. |
| K-AS | `e as T`, `e!` | The kind of `e`, unchanged; except `[] as T` and `null as T`, which take ⟦T⟧. A cast never changes what the analyzer believes about a value. |

#### Operators, `await`, statements

| Rule | Construct | Requires | Kind |
| --- | --- | --- | --- |
| K-OP | `a + b`, `- * / % **`, `< > <= >=`, unary `+ -` | operands data-like or `Raw` | `Num` for `- * / % **` and unary `+`/`-`; `+` is `Num` when both are `Num`, else `Data`; comparisons `Data` |
| K-EQ | `a === b`, `a !== b`, `typeof a`, `!a` | any value kinds | `Data` |
| | `a == b`, `a != b` | both data-like, or one side the literal `null` or `undefined` | `Data` |
| K-LOGIC | `a ?? b`, `c ? a : b` | | kind of `a` ⊔ kind of `b` |
| | `a \|\| b` | | kind of `a` ⊔ kind of `b` |
| | `a && b` | | kind of `b` when `a` is not data-like (it is then only ever nullish or kept); otherwise kind of `a` ⊔ kind of `b` |
| | any of the above as a whole `ExpressionStatement` | | no join needed; the value is dropped |
| K-AWAIT | `await e` | S5. `e` is not a function, the module, `Raw` or `Unknown` | `Promise(κ)` → κ; any other κ → κ |
| K-FLOAT | `e;` as a statement with `e : Promise(…)` | | E-FLOAT: add `await`. A quality rule, not needed for soundness (the call is reported where it is written). |
| K-FOR | `for (const x of e)` | `e` is `Data` (→ `x : Data`), `List(κ)` (→ κ), `Tuple` (→ join), `Empty` | A pattern destructures as K-DESTRUCT. |
| | `for await (const x of e)` | `e : Stream(κ)` → κ; `List(Promise(κ))` → κ; otherwise as `for…of` | |
| | `for (let i = …; test; update)`, `while (test)`, `if (test)` | `test` any value kind but `Promise` (E-AWAITTEST) | |
| K-TRY | `catch (e)` | | `e : Unknown`, whatever its annotation. |
| K-THROW | `throw e;` | `e` is data-like or `Unknown` (rethrow) | An SDK object is never thrown: it would arrive in a `catch` as `Unknown`. |
| K-NOSPREAD | `{ ...e }`, `[...e]`, `f(...e)`, a rest property | `e` is never `Obj`, `Unknown`, `Opaque`, `Promise` or `Stream` | Spreading an SDK object copies its `client` and its lazy-field functions into a plain object. |
| K-RESULT | `return e;` directly in `main` | `main` has at least one. `e` is an object literal with the keys `data` (required), `reviews`, `images` only. `data` and `reviews` are data-like. `images` is a `List` or `Tuple` of `Obj(S)` with every receiver in the table's `images` set. | Matches what the host validates today (`{ data, reviews?, images? }`, at most two images). |

### 3.4 The report

```json
{
  "accepted": true,
  "calls": [
    { "key": "tasks.findSimilar", "hint": "read",  "at": ["5:33"] },
    { "key": "tasks.create",      "hint": "write", "at": ["10:28"] }
  ],
  "free":   [ { "key": "Task.webUrl", "at": ["11:40"] } ],
  "module": [ { "name": "render", "at": ["7:30"] } ]
}
```

- `calls`: every key added by K-SDKCALL or K-SDKPROP with `request: true`, with the
  table's hint class. This is the set a policy is evaluated on: any `deny` refuses
  the run, any `ask` is put to the user before it starts.
- `free`: members resolved with `request: false`. They need no permission and are
  listed so a reviewer can see how each kind was established.
- `module`: module functions called. No permission.
- A rejected program has `accepted: false` and `errors` (section 7); it has no report.

### 3.5 What is trusted

The soundness argument rests on three lists. Each item has a named check in the test
plan (3.7).

**The table (section 5) is right.**

- **T1. Complete members.** For every receiver, every string-keyed property an
  instance has (own, or inherited below `Object.prototype`) is `call`, `prop` or
  `hidden`. No receiver has a usable member named like an `Object.prototype` property,
  a G7 name, or `then`.
- **T2. Kinds are upper bounds.** Whatever a member returns, resolves to, yields or
  holds is in ⟦its kind⟧. A receiver set lists every class the value can be an
  instance of at run time, subclasses included. `data` means a D value: nothing typed
  `unknown` or `any` is called `data` unless it is JSON from the wire.
- **T3. Shapes.** A `list` is a real `Array`; a `record` is a plain object; a
  `promise` is a native promise; every non-data field of a record is listed.
- **T4. Free means free.** A member with `request: false` makes no request and enters
  no request-making member, including on a bare property read.
- **T5. No hooks.** No SDK object is a `Proxy` or a thenable, and none has a
  `Symbol.toPrimitive`, `Symbol.iterator` or `toJSON` that makes a request.
- **T6. Arguments stay data.** No SDK member stores a program array or object and
  later adds an SDK object or a function to it.
- **T7. Errors.** What the SDK throws is an `Error` whose `message`, `name` and
  `stack` are strings and whose `errorFields` are D values.
- **T8. Context.** `macro`, `session`, `execution` are instances of the receivers the
  table's `context` names.

**The host runs the program as analyzed.**

- **H1.** The accepted text runs unchanged as an ES module named `main.ts` (not
  `.tsx`), type-stripped by Deno; `main` is called once with a fresh object holding
  only `macro`, `session`, `execution`, `module` (those the run has).
- **H2.** `module` is a frozen object with a `null` prototype holding one async
  function per export of the module program. Each call serializes its arguments with
  `JSON.stringify`, posts them to the Worker, and returns `JSON.parse` of the reply
  text; a failure rejects with a new `Error(String(message))`. The Worker has no Macro
  credential and no handle on the main realm.
- **H3.** Nothing replaces a built-in prototype method or a global in S2 with
  something that calls into the SDK or the program (the bootstrap's own replacements
  of timers and `console` are fine).
- **H4.** The table was generated from the SDK build that is bundled into the run
  (matching fingerprint).
- **H5.** A request-making SDK member is entered from program code only by a call or
  property read in the program text; the SDK itself may call its own members while
  serving one, and those inner calls belong to the outer key (open question Q3).

**ECMAScript behaves as specified in the pinned Deno.**

- **E1.** A name that is not declared in the module resolves to a global; there is no
  other source of bindings.
- **E2.** The built-in methods of the data prototypes (`Object`, `Array`, `String`,
  `Number`, `Boolean`, `Date`, `RegExp`, `Map`, `Set`, `Error`, the iterators), called
  on D values with D arguments and program callbacks, read and write only properties
  of those values, call only the callbacks they were given and the hooks listed in E3,
  and return D values. None compiles code from a string.
- **E3.** The language calls a function implicitly only through: `then` (await and
  promise resolution), `toString`/`valueOf`/`Symbol.toPrimitive` (coercion), `toJSON`
  (`JSON.stringify`), the iterator protocol, `Symbol.species`/`constructor` (array and
  promise creation), the `RegExp` `Symbol.replace`-family and `exec`, accessors, and
  `Proxy` traps.

### 3.6 Soundness

**Claim.** Let program P be accepted with report R under a table satisfying T1–T8,
run by a host satisfying H1–H5, on an engine satisfying E1–E3. Then in every run of P:

1. whenever a request-making SDK member with key *k* is entered from program code,
   *k* ∈ `R.calls`;
2. every argument that reaches a module function is a D value (no SDK object, no
   function, no credential);
3. the only program code that runs is the text of P.

It is proved by five invariants that hold at every step of a run.

- **P1. One reading.** The tree the analyzer checked is the tree Deno runs. By
  construction every production is a subset of the ECMAScript/TypeScript production
  of the same name, with the same precedence and associativity; G1 and G2 remove
  every place where a line break changes the parse; G4 removes the one place where
  TypeScript and JavaScript disagree on tokens this grammar keeps; the lexer keeps
  all four line terminators and rejects every character it does not treat exactly as
  ECMAScript does. Types are only erased.
- **I1. Data is inert.** Every expression of kind `Data`, `Num` or `Empty` evaluates
  to a D value: it holds no function, no accessor and no SDK object, at any depth.
  An expression of kind `Raw` evaluates to a D value or a built-in method function.
- **I2. Kinds hold.** Every expression of kind κ evaluates to a value in ⟦κ⟧, and a
  binding of kind κ holds a value in ⟦κ⟧ whenever it is read.
- **I3. SDK functions are not values.** No expression evaluates to an SDK member
  function, an SDK class, the raw client, or a prototype object. An SDK member
  function is entered from program code only at a K-SDKCALL site, and a getter only
  at a K-SDKPROP site.
- **I4. No ambient authority.** The program reads no global except the S2 built-ins
  in their listed forms.
- **I5. Parameters hold.** Every time a function body in P runs, each parameter holds
  a value in ⟦its kind⟧.

From I2 and I3 the claim follows. At a K-SDKCALL site `e.m(…)` with `e : Obj(S)`, I2
says the receiver is nullish (the call throws, nothing is entered) or an instance of
some `C ∈ S`. By T1, `lookup(C, m)` describes the property the engine finds: `hidden`
was rejected; `absent` means the property is missing and the call throws (T1 keeps
`Object.prototype`'s names out of every accepted call); `call`
means the member with key `C.m` is entered, and the rule put `C.m` in R when its
`request` is true (T4 covers the rest). K-SDKPROP is the same for getters. By I3
there is no other way in. Part 2 is K-MODULE with I1 and H2. Part 3 is I4 with E2
(nothing compiles a string) and K-NOFN (the program's functions are its text).

**Why each invariant survives each construct.** The table walks the whole grammar.
"Value" below is what the construct evaluates to at run time.

| Construct | Why I1–I5 still hold after it |
| --- | --- |
| Identifier (K-NAME, S1–S3) | It is a program binding (I2 by its declaration) or an S2 built-in in a listed form. By E1 nothing else can be named, and S3 means no declaration changes what a built-in name refers to. `macro`, `session`, `execution` hold T8's objects; `token` and `hosts` are not in the object H1 passes. (I4) |
| `const`/`let` (K-BIND, K-BIND-T) | The binding's kind is the initializer's, or an annotation the initializer fits. Fitting is safe: `Nil` is in every ⟦κ⟧; widening a receiver set only adds allowed classes to an immutable handle; containers must be equal, so no second view of an array can admit a value the first view excludes. (I2) |
| Pending bindings (K-PENDING) | A pending binding holds an empty array or a nullish value until the occurrence that fixes its kind, and every occurrence that could write a value into it (`=`, `push`, being passed where a list is expected) is checked against the kind once fixed. Occurrences that leave it pending (`.length`, equality, `typeof`, `!`) do not depend on what it holds. The kind is one kind for the binding's life, whatever order the loop or closure runs the statements in. (I2) |
| Assignment (K-ASSIGN, G3, S4) | The right side fits the binding's kind. Only `let` names are written, and only by statements. (I2) |
| Member assignment (K-ASSIGN-M) | Into data: the value is D, so the object stays D whatever the key is. A key of `__proto__` makes the object's prototype a D object or is ignored; a key of `then`, `toJSON`, `toString` or `constructor` stores a non-function, which every hook in E3 ignores. Into a list or record: the value fits the element or field kind. SDK objects, tuples, built-ins and the module are never written, so T1's member lists and E2's prototypes stay as they were. (I1, I2, H3) |
| Literals (K-LIT, K-ARRAY, K-OBJECT, K-TEMPLATE) | Primitives are D. An array or object literal holds exactly the values of its elements, with their kinds; a literal of data-like values is a new D object (no methods, no accessors: the grammar has neither, and K-NOFN keeps functions out). A computed key and its value are data-like. A template coerces data-like or `Raw` values: by I1 and E2 the `toString`/`valueOf` found is a built-in. (I1, I2) |
| Read on data (K-MEMBER) | For a D value `v`, `v.p` is an own property (D), a property of a D prototype (D), or a property of a built-in data prototype. The last is a function exactly when `p` is in MethodNames (the list is generated from the pinned engine), and then the kind is `Raw`, not `Data`. `constructor`, `__proto__` and the accessor-defining names cannot be written (G7). (I1) |
| `Raw` (K-RAW) | A possible built-in function flows only into a primitive conversion, a comparison or a test. Converting a function to a string or number calls `Function.prototype.toString`, a built-in that returns a string. It is never stored in an object, passed or called, so I1 never sees it. (I1) |
| Index (K-INDEX) | The key is a `Num`: its property key is a number's string form, `"undefined"` or `"null"`, never the name of a prototype member, so the read is an element, an own property or `undefined`. On a `List(κ)` that is an element in ⟦κ⟧ (T3 and K-ASSIGN-M keep lists free of other own properties). A string literal is K-MEMBER. No other key is accepted. (I1, I2) |
| Read on an SDK object (K-SDKPROP) | T1 and T2: the value is in the `prop` kind; a method or lazy field is never read without a call, so its function never becomes a value. (I2, I3) |
| SDK call (K-SDKCALL) | Shown above. The result is in the joined `returns` (T2). Arguments carry no function, so the SDK cannot call back into P; T6 says the SDK does not alter the data it was given. (I2, I3, I5) |
| Data method (K-DATACALL) | The receiver is D, so by I1 its own properties are not functions and `v.m` is a built-in method of a data prototype or a non-function (the call throws). For each allowed `m`, every data prototype that defines `m` passes its callbacks the arguments the table lists and returns a D value or, for `map`/`flatMap`, a new array of the callback's results (E2; the test plan checks the set of prototypes per name). So callbacks get what K-CALLBACK assumed and the result has the stated kind. (I1, I2, I5) |
| List method (K-LISTCALL) | The receiver is a built-in sequence with no own properties but its elements (T3, K-ASSIGN-M), so `m` is the built-in. Elements are in ⟦κ⟧, so callbacks receive ⟦κ⟧, an index and the list itself. Mutators are checked against κ; rows marked fresh return new arrays. `join` and `toString`, which would coerce SDK objects, are not list methods. (I2, I5) |
| Built-ins (K-BUILTIN) | Each S2 form is the engine's built-in (I4, H3), applied to the kinds listed. `Object.fromEntries`, `Object.assign` and `JSON.parse` build D objects from D values under any key, which is safe for the reason member assignment is. `JSON.stringify` has no replacer and `JSON.parse` no reviver, so neither takes a function. `Promise.all` and its siblings resolve each element by looking up `then`: on a native promise that is the built-in; on D it is a non-function (I1); on an SDK object it is absent (T5). `new Date/Map/Set/Error` build D objects. (I1, I2) |
| `await`, `then`/`catch`/`finally` (K-AWAIT, K-THEN) | Awaiting a native promise yields a value in its kind (T2, T3). Awaiting anything else returns it unchanged, by the `then` argument above. `then` on a `Promise` kind is `Promise.prototype.then`; its callbacks receive the fulfilled value (κ) or the rejection (`Unknown`). (I2, I5) |
| Functions and calls (K-FN, K-FN-FWD, K-CALL, K-CALLBACK, K-NOFN) | A function value exists only as a `const`/declaration name or inline in a callback position, so it is invoked only by a direct call (arguments checked against parameter kinds; missing ones are `undefined`, in every ⟦κ⟧) or by a built-in in a callback position (arguments as tabulated). It is never stored in data, returned, or handed to the SDK or the module, so nothing else can invoke it. Its body's calls are in R whether or not it runs. Recursion and forward calls use a declared result kind or the assumption `Data`, which is checked when the body is analyzed. (I5, I2) |
| Annotations and casts (K-ANNOT, K-AS) | An annotation is a claim the rules check at every use; a cast changes no kind. A wrong annotation can only cause a rejection. (I2) |
| Operators (K-OP, K-EQ, K-LOGIC) | Arithmetic, comparison and loose equality take data-like or `Raw` operands, so the coercion hooks they call are built-ins (I1, E2). `===`, `typeof`, `!`, `?:`, `??`, `\|\|`, `&&` call nothing; their results are joins of operand kinds. (I1, I2) |
| `for…of`, `for await`, destructuring, spread (K-FOR, K-DESTRUCT, K-NOSPREAD) | The iterator protocol runs on data (built-in iterators, by I1), on lists (built-in), or on an SDK stream, whose requests belong to the SDK call that created it (reported there). SDK objects are never iterated or spread, so their own properties (`client`, lazy-field functions) are never copied into data. (I1, I2, I3) |
| `try`/`catch`/`throw` (K-TRY, K-THROW) | A caught value is `Unknown`: only `message`, `name`, `stack` and the table's error fields are read (T7), plus `String(e)` and `instanceof Error`. The program throws only data or a caught value, so no SDK object arrives in a `catch` from P itself. (I1, I2) |
| Module (K-MODULE, H2) | Arguments are data-like, so D (I1); H2 serializes them, so even a D value loses its identity. The result is `JSON.parse` output: D. `module` has no other use, and `then` is not callable on it. (I1, claim 2) |
| `return` in `main` (K-RESULT) | `data` and `reviews` are D; serializing them calls only built-in `toJSON` (`Date`). `images` holds SDK image objects, whose `toJSON` is request-free (T5). (claim 1) |
| Everything not in the grammar | `this`, classes, accessors, `new` on anything but four data constructors, tagged templates, `import`, `with`, generators, `delete`, `in`, labels, and the comma operator do not parse, so the hooks in E3 that need them (accessors, proxies, species, `Symbol`-keyed methods) cannot be set up. |

**What over-reports.** Dead code, uncalled helpers, both arms of every branch, and
every class in a receiver set (a search hit's `entity` is one of about ten classes;
`hit.entity.content()` reports each class that has `content`). None of it
under-reports.

### 3.7 Test plan hooks

- **Differential oracle (the main test).** A test-only membrane wraps every SDK
  object the program can reach and records `receiver.member` for each call and getter
  read, against a fake transport. For every corpus program, generated program and
  fuzz case that the analyzer accepts: recorded request-making keys ⊆ `R.calls`, and
  every value returned by a member is checked against its table kind (T1–T4).
- **Prototype census.** A Deno test enumerates the function-valued property names of
  the data prototypes and fails if they differ from the committed MethodNames, if
  the set of prototypes defining an allowed data method changed, or if an accessor on
  one of them (other than a G7 name) returns anything but a primitive (E2). It runs when
  `DENO_VERSION` changes, like `every_node_builtin_but_the_allowed_ones_is_unavailable`.
- **Parser agreement.** Every accepted corpus program is parsed by TypeScript and by
  the pinned Deno's own transpiler (which is what strips the types at run time), and
  the three trees compared after type erasure (P1); every rejected one keeps its
  error code.
- **Attack corpus.** Section 6, one file per row, each asserting its rejection code or
  its report.
- **Documentation corpus.** Every `typescript` example in `SKILL.md`, the guides and
  the SDK's `@agent` TSDoc is run through the analyzer, as
  `every_documented_example_type_checks` runs them through the type checker today.

---

## 4. Decisions

Each: what was kept or removed, and why. "Sound" always means the claim in 3.6.

Calibration came from the guides agents are taught from (`crates/ai/code_mode/agent_code_mode/SKILL.md`,
the `toolset/` guides, the SDK's `@agent` TSDoc) and from a TypeScript-compiler survey
of `packages/sdk` (194 classes; about 1,620 callable public members, counting an
inherited member once per class that has it): about 1,025 return plain data (120 of
them through an `unknown`), 375 a single SDK object (84 of those synchronously:
selectors), 81 a list of SDK objects, 34 an async stream, 7 bytes or blobs, and
**129 return data with SDK objects nested inside** (`{ task, name, similarity }[]`,
search hits, summaries). 375 declared "methods" are properties holding a function
(lazy fields). `delete` is a method of 34 SDK classes, `search` of 10, `join` of 3:
names shared with built-in data methods.

- **D1. Program shape: unchanged.** `export async function main({ macro, session,
  execution, module }: CodeContext)`, returning `{ data, reviews?, images? }`, is
  exactly today's contract plus `module`. *Why:* agents and every guide already write
  it; the host loads `main.ts` the same way. **Exposed:** `macro`, `session`,
  `execution` (SDK objects with kinds from the table) and `module`. **Not exposed:**
  `token`, `hosts`, `webAppUrl` (they exist only to build a second client, which
  would be an unanalyzed root, and the token is the credential the module must never
  see), and `sessionId`/`executionId` (use `session.id`, `execution.id`).
- **D2. The module is `module.f(args)`.** It comes in through `main`'s parameter, so
  the language needs no import form, and every call is visibly a module call. Calls
  are async (they cross a Worker boundary) and always return data. Arguments must be
  data, checked statically; the host serializes them, so nothing but JSON can cross
  even if the analysis were wrong. `module` is not a value: it cannot be stored,
  passed, destructured or awaited.
- **D3. Result.** `data` and `reviews` must be plain data; `images` is a list of SDK
  image objects (`await canvas.render()`), as today. Returning an SDK object in `data`
  is refused: today it silently serializes to `{ id, detail }`, which the guides
  already tell agents not to return. Reviews are returned as today, as
  `await review.reference()` values, which are data.
- **D4. `const` and `let`: both kept.** A binding has one kind for its whole life, so
  a closure, a loop and a later statement all see the same thing. `let` may be
  reassigned with values that fit. `var` is removed (hoisting, redeclaration).
- **D5. Aliasing SDK objects: unrestricted.** `const task = macro.tasks.byId(id)`,
  `const { tasks, documents } = macro`, a task in an array, in an object, passed to a
  helper: all fine, because the kind travels with the value. The root and namespaces
  are ordinary SDK objects with a receiver of their own, not special syntax. *What
  is restricted is methods, not objects:* a method is called where it is named and is
  never a value, so the key of every call is in the text of the call.
- **D6. Unions are sets of receivers.** `Task | Document` is `Obj({Task, Document})`
  and a call on it reports both keys; a class that lacks the member contributes
  nothing (it would throw). A union of an SDK object with data, or of two shapes, is
  refused, because a data method and an SDK method can share a name (`join`,
  `delete`, `search`) and the analyzer must know which one a call is. There is no
  narrowing in v1 (Q8): `if (hit.type === 'document')` does not shrink the set, which
  costs extra prompts, never soundness. A class name in an annotation means exactly
  that class: a helper that takes both says `Task | Document`.
- **D7. Lists and records are invariant; literals are fresh.** See 3.1. TypeScript's
  covariant arrays are unsound in exactly the way that matters here.
- **D8. Empty starts are inferred from first use.** `const out = []; … out.push(task)`
  and `let found = null; … found = task` work without annotations, because that is
  what agents write (the `ai` guide's `threads.push(thread)`). The first use that says
  what the binding holds fixes its kind; a conflicting later use is an error naming
  both lines. An annotation (`const out: Task[] = []`) or cast (`[] as Task[]`) says
  it up front. This is the only inference across statements, and it is one slot per
  binding filled once, not a constraint solver.
- **D9. Results with SDK objects nested in data: described structurally.** About 130
  members return records, or lists or streams of records, that hold SDK objects.
  The table gives each a `Record`/`List` kind, so `match.task.id`,
  `summary.owner.name()` and `updates.items` just work. The previous spike's opaque
  "mixed" survives only as `Opaque`, for the few results that are not a clean shape.
- **D10. Loops over lists of SDK objects: all forms.** `for (const t of tasks)`,
  `tasks.map(async (t) => …)`, `tasks.filter`, `tasks[i]`, `Promise.all(tasks.map(…))`.
  The loop variable or callback parameter gets the element kind. `join` and
  `toString` are not available on such lists.
- **D11. Streams: `for await`, with `break`.** A `search`/`recent`/`inbox` call
  returns `Stream(κ)`; the call is reported where it is written and the loop variable
  has kind κ. A stream can be held in a `const` and iterated later; `.next()` is not
  available. This is the pattern every guide teaches.
- **D12. User functions: declarations and `const` arrows, closures, recursion; not
  first-class.** Closures are sound because captured bindings never change kind.
  Recursion is sound because the report is every call in the text, independent of
  the call graph; only a recursive function that returns non-data needs a declared
  result type. A function may be called by name or given inline (or by name) as a
  callback to a built-in. It may not be stored in data, returned, or passed to
  another user function, the SDK or the module. *Why:* a function passed onward is
  invoked later with arguments the analyzer cannot see, and a function inside data
  turns every `then`/`toString`/`toJSON` hook into a call. The lost habit is the
  generic wrapper (`withRetry(() => …)`); the fix is to inline it.
- **D13. `await` and `.then`: both.** `await` is what agents write; `.then`, `.catch`
  and `.finally` are allowed on promise kinds because they are easy to type and
  agents use `.catch(() => null)` inside fan-outs. A promise may be held and awaited
  later (`const p = a(); const q = b(); await p;`) or collected by `Promise.all`. A
  promise dropped as a bare statement is an error (K-FLOAT): not for soundness, since
  the call is already reported, but because production guidance requires every
  started call to finish. `new Promise` is not available.
- **D14. Type annotations: allowed, checked, never trusted.** On parameters, variable
  declarations, function declarations' results, `catch`; plus `as` and `!`. A small
  type grammar (2.5) covers what agents write for SDK values. Parameters need them
  anyway under the strict type check, and for the analyzer a parameter's annotation
  *is* its kind, which makes every function analyzable once, with errors at the call
  that passes the wrong thing. No annotation can make the analyzer believe something
  it has not checked: `x as any` changes nothing, `(t: string)` on a callback over
  tasks is an error.
- **D15. Optional chaining: kept for members and method calls, removed for optional
  calls.** `task?.rename(x)` reports `Task.rename` like `task.rename(x)`. `f?.()` and
  `obj.method?.()` are how a program probes for members; the guides already ban them.
- **D16. Spread and destructuring: kept on data, lists and records; refused on SDK
  objects.** `[...a, ...b]`, `{ ...defaults, ...opts }`, `f(...args)` to built-ins,
  `const { id, name } = row`, `const [first, ...rest] = list`. Destructuring an SDK
  object reads properties by name (`const { tasks } = macro`), which the table
  resolves; spreading one would copy its client and lazy-field functions into data.
- **D17. `try`/`catch`/`finally`: kept.** The caught value is `Unknown`: `error.message`,
  `error.name`, `String(error)`, `error instanceof Error`, and the SDK's error fields
  (`status`). `throw` takes data, `new Error(…)`, or a caught value. `Promise.allSettled`
  gives `reason` the same kind.
- **D18. Template literals and regex: kept; tagged templates removed.** Substitutions
  are data. A regex literal is data; `replace`/`replaceAll` may take an arrow, which
  receives strings. A tagged template is a function call in disguise (and the SDK's
  `msg` tag would need an import; Q10).
- **D19. Left out for smallness, not soundness:** `switch`, `do…while`, labels,
  bitwise operators, `function` expressions, default exports, rest parameters,
  `delete`, `in`, `void`, the comma operator, assignments inside expressions. Each has
  a specific error naming the replacement. `switch` is the likeliest to be missed (Q11).
- **D20. Reading data: fixed names and numeric indexes.** `row.title`, `row['due-date']`,
  `rows[i]`, `rows[rows.length - 1]`. A computed string key is refused on reads
  (`obj[key]` can be `obj['constructor']`); writes with computed keys are allowed
  (`counts[k] = n`), as are `{ [k]: v }` and `Object.fromEntries`, because storing
  data under any name is harmless. `Map` and `Set` (of data) are the dictionary
  types. A field whose name is also a built-in method (`trigger.at`, `prop.values`,
  `view.filter`) reads as `Raw` and must be wrapped (`String(trigger.at)`), because on
  a string or array the same expression yields a function. This is the least natural
  rule in the language; it is the price of data that provably holds no function
  without a run-time check, and the error names the fix.
- **D21. Semicolons required, identifiers ASCII.** G1 and 2.1. Both are subsets, both
  remove a class of parser disagreement, both have one-line errors.
- **D22. What is reported.** Every member that makes a request, keyed by the receiver
  it is called on (`Task.rename`, never `Document.rename`, for a task). Selectors and
  other request-free members (`byId`, `webUrl`, `toMention`, `canvas()`) need no
  permission and are listed as free. Lazy fields are members (`Document.name`).
  Request-making getters are reported at the property read.
- **D23. No callbacks into the SDK.** An SDK argument is data and SDK objects. The
  only SDK members that take functions today are `macro.events.*`, which are hidden
  along with `macro._client` and `macro.requestedAs` (a second root acting as someone
  else).
- **D24. The TypeScript check stays, after the analyzer.** The analyzer (microseconds,
  in-process, precise messages) runs first; `deno check` then catches wrong argument
  shapes and field names as today. The language is designed so that a program the
  type checker accepts rarely trips the analyzer for a reason the type checker would
  not also explain.
- **D25. Soundness is static; the run time adds a backstop, not a dependency.** The
  argument in 3.6 needs no frozen prototypes or patched globals. Recommended anyway:
  enforce the report at run time (Q2).

---

## 5. The SDK kind table

One JSON file, `kinds.json`, generated from the SDK with the TypeScript compiler,
embedded in the Rust analyzer at build time (like `operations.json` and
`sdk-types.json` in `crates/code_mode_assets`), and stamped with the SDK fingerprint.

### 5.1 Format

```jsonc
{
  "version": 1,
  "sdk": "<sdk_fingerprint>",

  // What main's parameter holds.
  "context": {
    "macro":     { "object": ["macro"] },
    "session":   { "object": ["AgentSession"] },
    "execution": { "object": ["CodeExecution"] }
  },

  // One entry per receiver. Members are flattened: Task lists everything a Task
  // instance has, inherited members included.
  "receivers": {
    "macro": {
      "members": {
        "tasks":         { "prop": { "kind": { "object": ["tasks"] } } },
        "webAppUrl":     { "prop": { "kind": "data" } },
        "myPrincipalId": { "call": { "returns": { "promise": "data" }, "request": true, "hint": "read" } },
        "_client": "hidden", "events": "hidden", "requestedAs": "hidden"
      }
    },
    "tasks": {
      "members": {
        "byId":        { "call": { "returns": { "object": ["Task"] }, "request": false } },
        "create":      { "call": { "returns": { "promise": { "object": ["Task"] } }, "request": true, "hint": "write" } },
        "findSimilar": { "call": { "returns": { "promise": { "list": { "shape": "SimilarTask" } } }, "request": true, "hint": "read" } },
        "search":      { "call": { "returns": { "stream": { "object": ["Task"] } }, "request": true, "hint": "read" } }
      }
    },
    "Task": {
      "class": "Task", "extends": "Document",
      "members": {
        "id":        { "prop": { "kind": "data" } },
        "name":      { "call": { "returns": { "promise": "data" }, "request": true, "hint": "read", "lazy": true, "declaredIn": "Document" } },
        "rename":    { "call": { "returns": { "promise": "data" }, "request": true, "hint": "write", "declaredIn": "Document" } },
        "favorite":  { "call": { "returns": { "promise": { "object": ["Task"] } }, "request": true, "hint": "write", "declaredIn": "FavoritableEntity" } },
        "completed": { "call": { "returns": { "promise": "data" }, "request": true, "hint": "read" } },
        "webUrl":    { "call": { "returns": "data", "request": false } },
        "access":    { "prop": { "kind": { "object": ["Task.access"] } } },
        "canvas":    { "call": { "returns": { "object": ["Task.canvas"] }, "request": false } },
        "client": "hidden", "detail": "hidden", "fetch": "hidden", "toJSON": "hidden"
      }
    },
    "Task.access":           { "members": { "grant":   { "call": { "returns": { "promise": "data" }, "request": true, "hint": "delete" } } } },
    "CodeExecution.reviews": { "members": { "create":  { "call": { "returns": { "promise": { "object": ["SessionReview"] } }, "request": true, "hint": "write" } } } },
    "CodeExecution.views":   { "members": { "present": { "call": { "returns": { "promise": "data" }, "request": true, "hint": "write" } } } }
  },

  // Names usable in type annotations, and shapes shared by several results.
  "types": {
    "Macro":       { "object": ["macro"] },
    "Task":        { "object": ["Task"] },
    "SimilarTask": { "record": { "task": { "object": ["Task"] } } },
    "TaskSummary": { "record": { "task": { "object": ["Task"] }, "owner": { "object": ["User"] } } }
  },

  // Receivers whose instances may be returned in `images`; their toJSON is request-free.
  "images": ["StaticImage", "GeneratedImage", "CanvasRenderImage"],

  // Extra fields readable on a caught error, all data.
  "errorFields": ["status", "data"]
}
```

A kind is one of:

| JSON | Analyzer kind |
| --- | --- |
| `"data"` | `Data`: a D value (3.1). Includes `void`, `Date`, and JSON typed `unknown`. |
| `{ "object": [receivers…] }` | `Obj(S)`. Every class the value can be, subclasses included. |
| `{ "list": K }` | `List(K)`; a list of data is written `"data"`. |
| `{ "tuple": [K…] }` | `Tuple`. |
| `{ "record": { field: K } }` | `Record`, listing only non-data fields. |
| `{ "shape": name }` | a reference into `types`. |
| `{ "promise": K }`, `{ "stream": K }` | `Promise(K)`, `Stream(K)`. |
| `{ "oneOf": [K…] }` | a union of record variants or classes; the loader joins it (fields missing from a variant are nullable) and turns it into `"opaque"` with a warning if the join does not exist. |
| `"opaque"` | `Opaque`: bytes, `Blob`, a `Map` of SDK objects, a data-or-object union. |

The loader's join of a `oneOf` is field by field and element by element, which is
sound for a value the SDK has just produced; it is not the analyzer's ⊔, which keeps
containers invariant because program values are shared.

A member is `"hidden"`, `{ "prop": { kind, request?, hint? } }`, or
`{ "call": { returns, request, hint?, lazy?, declaredIn? } }`. `hint` is the existing
`read | write | send | delete` class from the `@readonly/@write/@send/@destructive`
tags and is required when `request` is true. `declaredIn` lets a policy group an
inherited method with its declaration (Q4).

The Rust loader rejects a table in which: a receiver named in a kind has no entry; a
usable member is named `then`, a G7 name, or an `Object.prototype` property (T1); a
request-making member has no hint; `images` names a receiver without a hidden
`toJSON`; or a `shape` reference is missing.

### 5.2 What `packages/sdk-mcp`'s generator must add

`scripts/generate.ts` already builds the TypeScript program, finds namespaces from
`Macro`'s readonly properties, walks sub-object steps (`stepsOf`), reads the hint
tags (`hintsOf`), detects async iterables (`returnShape`), and converts *parameter*
types to schemas (`convert`). The kind table is a second output of the same program,
written by a sibling script that shares those helpers. It differs from the MCP
catalog in these ways:

| # | Addition | Today | Needed |
| --- | --- | --- | --- |
| N1 | **Return kinds** | `returnShape` records only `iterable` and `sync`; results are not described. | A `kindOf(type)` beside `convert`: SDK class → `object`; array/tuple → `list`/`tuple`; `Promise<T>` → `promise`; async iterable → `stream`; an object type → `record` of its non-data properties (or `"data"` if none); a union → `oneOf`; `Uint8Array`, `Blob`, `Response`, a function type, a `Map`/`Set` holding SDK objects → `"opaque"`; `this` → the receiver being flattened; everything else → `"data"`. |
| N2 | **Selectors** | Skipped: `SKIPPED_METHODS` (`byId`), and any synchronous call returning a handle class. | Listed as `call` with `request: false`. They establish kinds. |
| N3 | **Lazy fields** | Not seen: `publicMethods` takes `MethodDeclaration`s only, and `readonly name = this.field('documentName')` is a property (375 such members). | Every public property whose type has a call signature is a `call` with `lazy: true`, `request: true`, hint `read` (a `field`/`mappedField` accessor only reads; any other function-valued property needs a tag). |
| N4 | **Inherited members per receiver** | `methodsOf` climbs abstract bases only, so `Task` has 3 operations and no `rename`. | Flatten the whole chain into each concrete class (`checker.getPropertiesOfType`, with the member's type taken at that class so `Promise<this>` becomes `Task`). Keep `declaredIn`. |
| N5 | **Sub-object receivers** | `stepsOf` follows readonly class-typed properties and argument-free synchronous calls. | Also object-literal sub-namespaces (`CodeExecution.reviews`, `.views`, `AgentSession.codeExecutions`, `CallRecord.recording`) and constructor-parameter properties (`anchor.document`, `row.table`). Each owner gets its own receiver (`Task.access`, not a shared `EntityAccess`), so keys stay per receiver. |
| N6 | **Properties and getters** | Not listed. | Every public non-function property is a `prop` with its kind (`id` → data, `macro.tasks` → object). A getter that awaits (`PropertyDefinition.displayName` returns a promise) is a `prop` with `request: true` and a hint. |
| N7 | **Hidden members** | Private and underscore members are simply skipped. | Listed as `"hidden"`, because TypeScript `private` and `protected` exist at run time: `client`, `detail`, `fetch`, `mutate`, `field`, `_client`, `opts`, plus `toJSON`, statics, `macro.events`, `macro.requestedAs`, and any member taking a function parameter. |
| N8 | **Everything public, not only what MCP can carry** | `@mcp-exclude`d members, overloaded methods, methods with opaque parameters and classes MCP cannot address are dropped or fail generation. | All included: the language can call them. Parameter types are not needed by the analyzer at all. |
| N9 | **`request`** | Not recorded. | `false` for a synchronous member whose result is not a stream; `true` otherwise. A synchronous member that starts a request without awaiting it must be tagged; the differential test (3.7) asserts no `request: false` member reaches the transport. |
| N10 | **Hints for everything that makes a request** | Required only for methods MCP exposes; about 30 public async methods are untagged today (`PasswordItem.disclose`, `Suggestion.accept`, `PipelineEntry.update`, `CodeExecution.reviews.create`, …). | Generation fails on a request-making member without exactly one hint, lazy fields excepted (N3). |
| N11 | **Exact receiver sets** | Not applicable. | Three hierarchies have concrete subclasses: `Document` ← `Task`, `Spreadsheet`; `EmailMessage` ← `EmailDraft`; `StaticImage` ← `GeneratedImage`, `CanvasRenderImage`. A result declared `Document` is `["Document"]` only if every return path constructs exactly `Document` (`new Document(…)`/`Document.byId(…)`, followed through one delegating call); otherwise `["Document", "Task", "Spreadsheet"]`. Back-references such as `canvas.document` are specialized per owner (`Task.canvas`'s `document` is `["Task"]`). Q7. |
| N12 | **`types`** | `definitions` holds parameter schemas. | Every SDK class name, `Macro`, and every exported interface or alias whose kind is not data (`SimilarTask`, `TaskSummary`, `CommentThread`, search hit types). The host declares the same names as ambient types for `deno check`. |
| N13 | **`unknown`/`any` in results** | Converted to `json` for parameters. | `"data"`, and the member is added to a reviewed list (`unknownAsData` in the snapshot): it is a claim that the value is JSON from the wire (`structuredCompletion`'s `result`, a database row's cells). |
| N14 | **`context`, `images`, `errorFields`** | None. | `context` from `crates/ai/code_mode/code_execution/core/src/context.rs`; `images` = `StaticImage` and its subclasses; `errorFields` from the public data properties of `MacroError`'s subclasses. |
| N15 | **A snapshot** | `tools.entity.json`, `tools.method.json`. | `kinds.snapshot.json` in the same directory: one line per member (`Task.rename call promise(data) request write <Document>`), so a pull request that changes what a key returns, or whether it is free, shows it. |

---

## 6. Attack catalog

Each row is a test: the program, and the rule that rejects it or the reason it is
harmless. "Reported" means the program is accepted and the key is in the report, so
the policy decides.

**Hiding or disguising an SDK call**

| # | Program | Outcome |
| --- | --- | --- |
| A1 | `await macro._client.storage.createTaskHandler({ … });` | E-HIDDEN: `_client` is `hidden` on `macro` (K-SDKPROP). |
| A2 | `await macro['tasks']['create']({ name: 'x' });` | E-INDEX: an SDK object is never indexed. |
| A3 | `const k = 'delete'; await task[k]();` | E-INDEX, and E-CALLEE (a callee is a name or `.name`). |
| A4 | `const f = macro.tasks.create; await f({ name: 'x' });` | E-UNCALLED: a method is not a value. |
| A5 | `const { create } = macro.tasks; await create({ name: 'x' });` | E-UNCALLED: destructuring is a property read (K-DESTRUCT). |
| A6 | `await macro.tasks.create.call(macro.tasks, { name: 'x' });` (also `.apply`, `.bind`) | E-UNCALLED at `create`. |
| A7 | `ids.map(macro.tasks.byId)`, `p.then(task.delete)`, `'x'.replace(/x/, macro.tasks.create)` | E-UNCALLED: a callback is an arrow or a function name. |
| A19 | `if (false) { await task.delete(); }` and an uncalled helper that deletes | Reported: `Task.delete`. The report is every call in the text. |
| A31 | `const x = flag ? task : channel; await x.delete();` | Reported: `Task.delete` and `Channel.delete`. |
| A43 | `await task.rename('x'); await task.access.grant(user, 'view');` | Reported as `Task.rename`, `Task.access.grant` (the receiver it is called on), never only `Document.*`. |
| A45 | `const label = await definition.displayName;` | Reported: `PropertyDefinition.displayName`, a request-making getter (K-SDKPROP). |
| A49 | `macro.tasks.byId(id).delete();` (no `await`) | E-FLOAT; and the key is collected before the error, so it could never go unreported. |
| A17 | `await { then: (resolve) => resolve(macro.tasks.create({ name: 'x' })) };` | E-FN: a function is not an object value. Even if it were, `tasks.create` is in the text and therefore in the report. |
| A44 | A member that exists on only one class of a union, to make the analyzer drop it | The class that has it is reported; the other would throw. |
| A51 | `await macro.routines.create({ steps: [{ type: 'code', source: 'export async function main({ macro }) { … }' }] });` | Reported: `routines.create`. The program inside the string runs later and is not seen here; the routine host must analyze it when the routine is saved (Q13). |

**Kind confusion: making the analyzer believe an SDK object is data, or one class another**

| # | Program | Outcome |
| --- | --- | --- |
| A26 | `const xs = ['a']; xs.push(channel); await xs[1].join();` | E-KIND at the `push`: `xs` is data. Otherwise `join` would be read as `Array.prototype.join`. |
| A27 | `const all: (Task \| Channel)[] = tasks; all.push(channel); await tasks[n].delete();` | E-MIXED at the declaration: lists are invariant (3.1). |
| A28 | `const add = (xs: (Task \| Channel)[], c: Channel) => { xs.push(c); }; add(tasks, channel);` | E-ARG at the call, same reason. |
| A29 | `const xs = []; for (const id of ids) { if (xs.length > 0) { xs[0].join(); } xs.push(macro.channels.byId(id)); }` | `xs[0]` fixes `xs` as data; the later `push` of a `Channel` is E-KIND. First use decides, whatever order the loop runs. |
| A30 | `let x = task; x = channel; await x.delete();` | E-KIND at the assignment. With `let x: Task \| Channel` both keys are reported. |
| A32 | `tasks.map((t: any) => t.secret())`, `(task as any).client` | E-ARG: a `Task` does not fit a data parameter. A cast changes no kind, so `.client` is still E-HIDDEN. |
| A33 | `const h = (c: Channel, i: number, all: string[]) => all[0].join(); channels.map(h);` | E-ARG: `map` passes the list itself third, and a list of channels does not fit `string[]` (K-CALLBACK). |
| A34 | `tasks['constructor']`, `tasks[name]` with a string `name` | E-BANNED (G7); E-KEY. |
| A39 | `try { throw channel; } catch (e) { await e.join(); }` | K-THROW (only data or a caught value is thrown); a caught value is `Unknown`, which has no methods (E-UNKNOWN). |
| A46 | A recursive or forward-called helper that returns a task with no result type | E-RETURNTYPE when its body is reached: the assumption "returns data" failed. |
| A38 | `const it = macro.tasks.search('x'); const first = await it.next();` | E-NOMEMBER: a stream is only iterated with `for await`. |

**Escaping the subset**

| # | Program | Outcome |
| --- | --- | --- |
| A8 | `[].constructor.constructor('return globalThis')();` | E-BANNED (G7); also E-CALLEE (the result of a call is not a callee). |
| A9 | `const k = 'constructor'; ({})[k][k]('return process')();` | E-KEY: a computed key must be a number. |
| A10 | `globalThis`, `eval(…)`, `Function(…)`, `import('…')`, `Deno`, `fetch`, `Reflect`, `Symbol`, `setTimeout('code')` | E-NAME (S1); `import(` is a refusal production. |
| A11 | `import { Macro } from '@macro-inc/sdk'; const m = new Macro({ token });` | E-IMPORT; E-NEW; and `token` cannot be named (A12). |
| A12 | `main({ macro, token }: CodeContext)`, or `main(ctx: CodeContext)` then `ctx.token` | E-CONTEXT (G5): the parameter is a pattern of the four names. |
| A20 | `Array.prototype.map = …`, `[].__proto__.push = …`, `Object.defineProperty(…)`, `Object.setPrototypeOf(…)` | E-NOTVALUE (`Array` is not a value); E-BANNED; not S2 forms. No expression evaluates to a prototype object (I3). |
| A21 | `const Promise = …;`, `function String() { … }`, `const JSON = …;` | S3: a built-in name cannot be bound. |
| A18 | `{ get x() { … } }`, `{ toJSON() { … } }`, `{ toString: () => … }` | No such production (methods, accessors); E-FN for the arrow. |
| A35 | `const f = 'abc'.replace; f('a', 'b');` or `{ at: 'abc'.at }` | `'abc'.replace` is `Raw`: E-CALLEE (a data name is not callable), E-RAW (it cannot be stored). |
| A36 | `const o = { map: 5 }; o.map((x) => x);` | Accepted and harmless: `o.map` is not a function, the call throws. A function can never be put there (E-FN, I1). |
| A37 | `Object.fromEntries([['then', v]])`, `JSON.parse('{"__proto__": {"x": 1}}')`, `o[k] = v` with any `k` | Accepted and harmless: the values are data, so every hook finds a non-function (3.6, member assignment). |
| A42 | `new Function('…')`, `new Proxy(…)`, `new task.constructor(…)`, `class X { … }`, `this` | E-NEW, E-BANNED, E-CLASS, E-THIS. |
| A50 | `for (const k in macro) { … }`, `Object.keys(task)` | `for…in` does not exist; `Object.keys` takes data. |
| A41 | `macro.requestedAs(user).tasks.create({ … })`, `macro.events.listen(handler)` | E-HIDDEN. |
| A40 | `catch (e) { const r = await e.response.json(); }` | E-UNKNOWN: only `message`, `name`, `stack` and the listed error fields. |

**Parser disagreement**

| # | Program | Outcome |
| --- | --- | --- |
| A22 | `m\u0061cro.tasks…` (an escaped letter), a Cyrillic `а` in a name, a zero-width character between tokens | E-CHAR. |
| A23 | `// note<U+2028>await macro.tasks.byId(id).delete();` | The lexer ends the comment at U+2028, as JavaScript does, so the call is seen and reported. `<!--` and a hashbang are rejected. |
| A24 | `const a = b` newline `(macro.tasks.create({ … }));` · `return` newline `{ data: … };` · `x` newline `++` newline `y;` | E-SEMI (G1); G2 for the line break after `return` and before `++`. |
| A25 | `run < Task > (macro)`, `g(a < b, c > (d))`, `a < b >` newline `c` | E-ANGLE (G4): TypeScript would read each as type arguments. Also unreachable by kinds: a comparison's operands are data, and data is never callable. |

**The module boundary and credentials**

| # | Program | Outcome |
| --- | --- | --- |
| A13 | `await module.leak(macro);`, `await module.leak({ task });`, `await module.leak([session]);` | E-MODULEARG: arguments are data. H2's JSON serialization would stop it anyway. |
| A14 | `await module.run(() => macro.tasks.create({ … }));` | E-FN. |
| A15 | `JSON.stringify(task)`, `` `${task}` ``, `String(macro)`, `console.log(execution)` | Kind errors: those take data. An SDK object's fields (its client) are never serialized by the program. |
| A16 | `{ ...task }`, `Object.entries(macro)`, `Object.assign({}, task)`, `const { ...rest } = task;` | E-SPREAD (K-NOSPREAD) and K-BUILTIN: they would copy `client` into data. |
| A47 | The module returns `{"constructor": …}`, `{"then": 1}`, `{"__proto__": …}` | Accepted and harmless: it is `JSON.parse` output, so data. |
| A48 | The module asks for the token | Nothing in scope holds it: not in `main`'s parameter (D1), not on any non-hidden member. |

---

## 7. Error catalog

Every error has the same five parts, written for the agent that has to fix it:

```
error[CODE] LINE:COL
    <the source line>
    <carets under the span>
found: <what is there, in the program's own words>
why:   <the reason it is not allowed>
write: <the allowed form, using the program's names>
```

Columns count characters from 1. The parser stops at the first error (missing
semicolons are collected); the analyzer reports up to 20, one per span. The 24 most
likely, with their exact text:

**E-SEMI: missing semicolon**

```
error[E-SEMI] 4:42
      const task = await macro.tasks.create({ name })
                                                     ^
found: the statement ends without `;` (also at 6:19, 9:3)
why:   statements must end with `;` so that line breaks never change what the program means
write: add `;` at each place listed
```

**E-IMPORT: an import**

```
error[E-IMPORT] 1:1
    import Handlebars from 'handlebars';
    ^^^^^^
found: an import
why:   an SDK program can reach only `macro`, `session`, `execution` and `module`
write: put code that needs a library in the `module` argument and call it as `await module.render(data)`; SDK class names such as `Task` are already available as types
```

**E-NAME: an unknown or unavailable name**

```
error[E-NAME] 5:21
      const res = await fetch(url);
                        ^^^^^
found: `fetch`, which is not declared in this program
why:   nothing is available here except `macro`, `session`, `execution`, `module` and the standard names (Promise, JSON, Object, Array, Math, Number, String, Boolean, Date, Map, Set, Error, console)
write: use the SDK (`macro.web.fetch(url)` for web pages), or move the request into `module`
```

**E-CONTEXT: main's parameter**

```
error[E-CONTEXT] 2:35
    export async function main({ macro, token }: CodeContext) {
                                        ^^^^^
found: `token` in main's parameter
why:   main receives only `macro`, `session`, `execution` and `module`; the SDK is already authenticated
write: export async function main({ macro }: CodeContext)
```

**E-UNCALLED: a method kept without calling it**

```
error[E-UNCALLED] 3:30
      const create = macro.tasks.create;
                                 ^^^^^^
found: `tasks.create` read without being called
why:   every SDK call must be written as `object.method(…)` so its permission can be checked before the program runs
write: call it where you need it: `await macro.tasks.create({ … })`; to reuse it, wrap it: `const create = (name: string) => macro.tasks.create({ name });`
```

**E-INDEX: indexing an SDK object**

```
error[E-INDEX] 3:9
      await macro['tasks'].create({ name });
            ^^^^^^^^^^^^^^
found: `[…]` on an SDK object (`macro`)
why:   SDK members are named with a dot so every call is visible
write: macro.tasks
```

**E-HIDDEN: an internal member**

```
error[E-HIDDEN] 3:23
      const client = macro._client;
                           ^^^^^^^
found: `_client`, an internal member of `macro`
why:   only the public SDK is available
write: use the SDK method for what you need; `macro` has: tasks, documents, channels, email, calendar, search, … (see DescribeCodeTools)
```

**E-NOMEMBER: no such member**

```
error[E-NOMEMBER] 6:16
      await task.setStatus('done');
                 ^^^^^^^^^
found: `setStatus`, which a Task does not have
why:   the call cannot be matched to an SDK method
write: a Task has: completed, slug, rename, edit, comment, setProperty, delete, … (ReadCodeDocs "Task" for all). Did you mean `setProperty`?
```

On a promise the `write` line is: `await it first: (await task.name()).trim()`.

**E-KIND: a value of the wrong kind for a variable**

```
error[E-KIND] 9:17
        results.push(task);
                     ^^^^
found: a Task pushed into `results`, which holds plain data (decided at 7:5, where `{ id, name }` was pushed)
why:   an array holds SDK objects or plain data, not both
write: push the data you need (`results.push({ id: task.id })`), or use a second array for tasks: `const tasks: Task[] = [];`
```

**E-ARG: an argument that does not fit a parameter**

```
error[E-ARG] 14:20
      await finish(task, 'done');
                   ^^^^
found: a Task passed to `finish`, whose first parameter `item` has no type and so is plain data (declared at 3:23)
why:   a parameter's type tells the checker what it holds
write: const finish = async (item: Task, note: string) => { … }
```

**E-MIXED: two kinds where one is needed**

```
error[E-MIXED] 8:18
      const target = isTask ? macro.tasks.byId(id) : 'none';
                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
found: a value that is a Task on one branch and plain data on the other
why:   a value is an SDK object or plain data, never either
write: use `null` for "nothing" (`isTask ? macro.tasks.byId(id) : null`) and test it with `if (target)`
```

For two different lists (`flag ? tasks : docs`) the `write` line is: `build a new
list: [...tasks, ...docs]`.

**E-KEY: a computed key**

```
error[E-KEY] 7:28
        const seen = counts[status];
                            ^^^^^^
found: `[status]` with a key that is not a number
why:   a computed key could name a built-in member such as `constructor`, so data is read by fixed name or numeric index
write: use a Map (`counts.get(status)`), loop with `Object.entries(counts)`, or a fixed name (`counts.open`); for an array position use `[Number(status)]`
```

**E-RAW: a field named like a built-in method**

```
error[E-RAW] 5:27
      const when = { at: trigger.at };
                                 ^^
found: `.at` read as a value; `at` is also a built-in method of strings and arrays
why:   on a string or array this expression would be a function, and data must never hold one
write: String(trigger.at)   (or Number(…), a template `${trigger.at}`, or a comparison)
```

**E-RESULT: main's return value**

```
error[E-RESULT] 12:18
      return { data: task };
                     ^^^^
found: a Task in `data`
why:   `data` is plain JSON for you to read; an SDK object is not
write: return { data: { id: task.id, name: await task.name(), url: task.webUrl() } };
```

Other forms of the same code: `return task;` ("main returns `{ data, reviews?, images? }`"),
an unknown key, `images` holding something that is not an SDK image.

**E-MODULEARG: something other than data sent to the module**

```
error[E-MODULEARG] 6:36
      const text = await module.render(doc);
                                       ^^^
found: a Document passed to `module.render`
why:   the module has no Macro access; only plain data crosses
write: read what it needs first: `await module.render({ name: await doc.name(), content: await doc.content() })`
```

**E-FN: a function used as a value**

```
error[E-FN] 4:33
      const result = await retry(() => macro.tasks.create({ name }));
                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
found: a function passed to `retry`
why:   functions can be called by name or given to built-in methods (`map`, `filter`, `then`, …), not stored or passed on
write: write the steps where they happen: `try { … await macro.tasks.create({ name }) … } catch (error) { … }`
```

**E-FLOAT: a promise that nothing waits for**

```
error[E-FLOAT] 8:5
        task.rename(title);
        ^^^^^^^^^^^^^^^^^^
found: `Task.rename` started and not awaited
why:   every started call must finish before main returns
write: await task.rename(title);
```

**E-SDKARG: something the SDK cannot take**

```
error[E-SDKARG] 5:41
      await macro.channels.byId(id).send(doc.name());
                                         ^^^^^^^^^^
found: a promise passed to `Channel.send`
why:   SDK methods take data and SDK objects
write: await it first: `.send(await doc.name())`
```

**E-SPREAD: spreading an SDK object**

```
error[E-SPREAD] 6:21
      const copy = { ...task, extra: 1 };
                        ^^^^
found: `...` on a Task
why:   spreading an SDK object copies its internals, not its fields
write: name what you need: `{ id: task.id, name: await task.name(), extra: 1 }`
```

**E-NEW / E-CLASS / E-THIS: constructors and classes**

```
error[E-NEW] 3:17
      const m = new Macro({ token, hosts });
                ^^^^^^^^^
found: `new Macro`
why:   only `new Date(…)`, `new Map(…)`, `new Set(…)` and `new Error(…)` are available
write: use the `macro` that main receives
```

**E-OPTCALL: an optional call**

```
error[E-OPTCALL] 5:29
      const title = await item.title?.();
                                    ^^^
found: an optional call `?.()`
why:   a member either exists or it does not; the checker has to know which method is called
write: await item.name()   (read the symbol with ReadCodeDocs if unsure)
```

**E-NODATAMETHOD: not a method of plain data**

```
error[E-NODATAMETHOD] 7:26
      const first = names.first();
                          ^^^^^
found: `first` called on plain data
why:   it is not one of the built-in string, array, Map, Set or Date methods
write: names[0]
```

**E-UNKNOWN: reading a caught error**

```
error[E-UNKNOWN] 10:24
        const body = error.response;
                           ^^^^^^^^
found: `.response` on a caught value
why:   what was thrown is not known; only `message`, `name`, `stack`, `status` and `data` can be read
write: error instanceof Error ? error.message : String(error)
```

**E-BANNED / E-ANGLE / E-SWITCH and other syntax** share one shape:

```
error[E-SWITCH] 6:5
        switch (hit.type) {
        ^^^^^^
found: a `switch` statement
why:   it is not part of this language
write: if (hit.type === 'document') { … } else if (hit.type === 'channel') { … } else { … }
```

| Code | `found` | `write` |
| --- | --- | --- |
| E-BANNED | `.constructor` (or `prototype`, `__proto__`, …) | nothing: "this name cannot be used" |
| E-ANGLE | `a < b > (c)`, `f(a < b, c > d)` | "TypeScript can read `< … >` here as type arguments; put each comparison in parentheses: `f((a < b), (c > d))`, and remove any type arguments from the call" |
| E-CALLEE | `(cond ? f : g)(x)`, `fns[0](x)`, `make()()` | "call a function by its name" |
| E-RETURNTYPE | a helper called before its definition, or calling itself, that returns a Task | "declare it with `function` and a result type: `async function load(id: string): Promise<Task> { … }`" |
| E-CHAR | a character outside ASCII in code | "use plain ASCII outside strings and comments" |
| E-REGEX | an invalid pattern or flag | the regular-expression parser's message |
| E-VAR, E-FUNCEXPR, E-DELETE, E-BITWISE, E-COMMA, E-LABEL, E-DO, E-GENERATOR, E-TAGGED, E-TYPEDECL, E-ARROWTYPE, E-TYPEARGS | the construct | `const`/`let`; an arrow function; build a new object without the key; `Math` functions; separate statements; `if`/`break`; `while`; a loop; a normal call; inline the type; move the result type to a `function` declaration; drop `<…>` |

---

## 8. Example programs

Each is accepted by the rules above; the comment block after it is the analyzer's
report. Hints are the SDK's tags (`read`, `write`, `send`, `delete`); a lazy field is
`read`. Ids are placeholders. Examples 2 and 3 are the programs in
`crates/ai/code_mode/agent_code_mode/SKILL.md`, unchanged except for the Handlebars import.

**1. List and update tasks**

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
// calls: tasks.search (read), Task.completed (read), Task.name (read), Task.rename (write)
// free:  Task.webUrl
// `task : Obj({Task})` from the stream; `rename` is declared by Document and reported as Task.rename.
// `renamed` starts Empty and is fixed as data by its first push (K-PENDING).
```

**2. Check for a duplicate, then create**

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
        duplicates: duplicates.map((match) => ({
          id: match.task.id,
          name: match.name,
          similarity: match.similarity,
        })),
      },
    };
  }
  const task = await macro.tasks.create({ name: title, markdown: body });
  return { data: { created: { id: task.id, name: title }, duplicates: [] } };
}
// calls: tasks.findSimilar (read), tasks.create (write)
// `similar : List(Record{ task: Obj({Task}) })`; `match.task.id` is data, so the mapped list is data.
```

**3. Read documents**

```typescript
// Read the start of the five most recent documents.
export async function main({ macro }: CodeContext) {
  const documents = [];
  for await (const doc of macro.documents.recent({ pageSize: 5 })) {
    documents.push({ id: doc.id, content: (await doc.content()).slice(0, 1000) });
    if (documents.length === 5) break;
  }
  return { data: { documents, coverage: 'Five recent documents' } };
}
// calls: documents.recent (read), Document.content (read)
```

**4. Send a channel message that mentions a document**

```typescript
// Tell the launch channel that the weekly notes are ready.
export async function main({ macro }: CodeContext) {
  const channel = macro.channels.byId('c-launch');
  const notes = macro.documents.byId('d-weekly-notes');
  const part = notes.toMention();
  const message = await channel.send({
    content: `The weekly notes are ready: ${part.tag}`,
    mentions: [part.mention],
  });
  return { data: { messageId: message.id, url: message.webUrl() } };
}
// calls: Channel.send (write)
// free:  channels.byId, documents.byId, Document.toMention, Message.webUrl
```

**5. Fan out over email threads with a typed helper**

```typescript
// Summarize the four newest inbox threads: subject, sender, start of the latest message.
async function summarize(thread: EmailThread) {
  const [subject, messages] = await Promise.all([thread.subject(), thread.messages()]);
  const latest = messages[messages.length - 1];
  return {
    id: thread.id,
    subject,
    from: latest ? await latest.from() : null,
    preview: latest ? (await latest.body()).slice(0, 300) : '',
    url: thread.webUrl(),
  };
}

export async function main({ macro }: CodeContext) {
  const threads = [];
  for await (const thread of macro.email.inbox({ pageSize: 4 })) {
    threads.push(thread);
    if (threads.length === 4) break;
  }
  const outcomes = await Promise.allSettled(threads.map(summarize));
  return {
    data: outcomes.map((outcome, index) =>
      outcome.status === 'fulfilled'
        ? outcome.value
        : { id: threads[index].id, error: String(outcome.reason) },
    ),
  };
}
// calls: email.inbox (read), EmailThread.subject (read), EmailThread.messages (read),
//        EmailMessage.from (read), EmailMessage.body (read)
// free:  EmailThread.webUrl
// `[thread.subject(), thread.messages()]` is Tuple(Promise(Data), Promise(List(Obj({EmailMessage})))),
// so `subject` is data and `messages` a list of messages. `threads` is fixed as List(Obj({EmailThread}))
// by its first push; `threads.map(summarize)` checks that against summarize's parameter.
// `outcome.reason` is Unknown; `String(…)` makes it data. `index` is Num, so `threads[index]` is a thread.
```

**6. Draft emails for review, with a module for the template**

`module`:

```typescript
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
// calls:  CodeExecution.reviews.create (write), SessionReview.reference (read)
// module: render
```

**7. Render a canvas and look at it**

```typescript
// Create a canvas with a three-step launch flow and look at the result.
export async function main({ macro }: CodeContext) {
  const doc = await macro.documents.createCanvas({ name: 'Launch flow' });
  const canvas = doc.canvas();
  await canvas.edit('Draw three boxes left to right: Plan, Build, Ship, joined by arrows.');
  const image = await canvas.render();
  return { data: { id: doc.id, url: canvas.webUrl() }, images: [image] };
}
// calls: documents.createCanvas (write), Document.canvas.edit (write), Document.canvas.render (write)
// free:  Document.canvas, Document.canvas.webUrl
// `images` holds Obj({CanvasRenderImage}), which is in the table's `images` set.
```

**8. Present a view**

```typescript
// Show the agent sessions that are waiting on the user.
export async function main({ macro, execution }: CodeContext) {
  const updates = await macro.agentSessions.updates();
  if (updates.items.length > 0) {
    await execution.views.present({ widgets: [{ type: 'agentUpdates', items: updates.items }] });
  }
  return { data: { waiting: updates.items.length } };
}
// calls: agentSessions.updates (read), CodeExecution.views.present (write)
// `updates.items` is a list of records holding sessions; it may be passed back to the SDK,
// and its `length` is data.
```

**9. Format with a module, then write and share**

`module`:

```typescript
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
// calls:  tasks.forPullRequest (read), tasks.summaries (read), User.name (read),
//         documents.create (write), Channel.send (write)
// free:   channels.byId, Document.webUrl
// module: digest
// `tasks` (a list of Task) is passed back to the SDK; `summary.owner : Obj({User})`.
```

**10. Search across kinds (a union of classes)**

```typescript
// Find items about "pricing" and read the start of the documents among them.
export async function main({ macro }: CodeContext) {
  const found = [];
  for await (const hit of macro.search.all('pricing', { maxItems: 8 })) {
    const item = { type: hit.type, id: hit.entity.id, url: hit.entity.webUrl(), excerpt: '' };
    if (hit.type === 'document') {
      item.excerpt = (await hit.entity.content()).slice(0, 400);
    }
    found.push(item);
  }
  return { data: { found } };
}
// calls: search.all (read), Document.content (read), Message.content (read),
//        and `content` of every other class in the hit union that has one
// free:  <Class>.webUrl for each class in the union
// `hit.entity : Obj({Document, Message, EmailThread, Chat, Project, …})`. There is no narrowing on
// `hit.type` (Q8), so the report is wider than what runs: an extra prompt, never a missed call.
```

**11. Create a task with an assignee and a due date**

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
// calls: users.search (read), tasks.create (write), User.name (read)
// free:  Task.webUrl
```

**12. Check back later with a routine**

```typescript
// Check on the deploy thread in ten minutes.
export async function main({ macro }: CodeContext) {
  const at = new Date(Date.now() + 10 * 60 * 1000).toISOString();
  const routine = await macro.routines.create({
    name: 'Check the 14:00 deploy',
    trigger: { type: 'once', at },
    steps: [
      { type: 'agent', instructions: 'Read the latest messages in the deploys channel and report whether the 14:00 deploy finished.' },
    ],
  });
  return { data: { routineId: routine.id, at } };
}
// calls: routines.create (write)
// Writing a key named `at` is fine; only reading `x.at` bare is restricted (K-MEMBER).
```

**13. Edit several documents and report failures**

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
// calls: Document.edit (write)
// free:  documents.byId
```

**14. One helper for two classes**

```typescript
// Leave matching notes on a task and on its spec document.
async function note(item: Task | Document, text: string) {
  await item.comment(text);
  return item.webUrl();
}

export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('t-9');
  const spec = macro.documents.byId('d-spec');
  const urls = [
    await note(task, 'Spec updated; see the linked document.'),
    await note(spec, 'Linked from the task.'),
  ];
  return { data: { urls } };
}
// calls: Task.comment (write), Document.comment (write)
// free:  tasks.byId, documents.byId, Task.webUrl, Document.webUrl
// `item : Obj({Task, Document})`: one call site, two keys.
```

**15. Share a document (a sub-object receiver)**

```typescript
// Give Dana view access to the spec.
export async function main({ macro }: CodeContext) {
  const [dana] = await macro.users.search('Dana');
  if (!dana) {
    return { data: { shared: false, reason: 'No user matches "Dana".' } };
  }
  const spec = macro.documents.byId('d-spec');
  await spec.access.grant(dana, 'view');
  return { data: { shared: true, sharedWith: await dana.name(), url: spec.webUrl() } };
}
// calls: users.search (read), Document.access.grant (delete), User.name (read)
// free:  documents.byId, Document.webUrl
```

**16. Count with a Map**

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
// calls: tasks.forPullRequest (read), tasks.summaries (read)
```

---

## 9. Open questions

Each with a recommendation. The design above assumes the recommendation.

- **Q1. Does `deno check` still run on the `sdk` program?** Recommended: yes, after the
  analyzer. The analyzer does not check argument shapes or field names, and the type
  check gives agents the member lists they rely on. It costs the second of latency it
  costs today. It requires the host to declare `CodeContext` with only the four names
  and `module` typed from the module program's exports (as async functions of JSON).
- **Q2. Enforce the report at run time?** Recommended: yes, as a backstop built from
  the same table: at bootstrap, wrap each public member of each SDK class so that a
  call whose key is not in the approved report throws before it sends anything. Start
  in audit mode (log, do not throw) to measure the analyzer against production
  programs. Also recommended: freeze the built-in prototypes and remove the `Function`
  constructors after the SDK loads. Neither is needed by the proof; both turn an
  analyzer or table bug into a failed call instead of an unapproved one.
- **Q3. Do calls the SDK makes on handles passed to it count?** `channel.send(body, {
  documents: [doc] })` may read `doc` internally. Recommended: no; the program called
  `Channel.send`, and that is the key. Otherwise the table needs a per-method list of
  what each parameter is used for.
- **Q4. A handle is a view, so per-class policy can be sidestepped.**
  `macro.documents.byId(taskId).delete()` is a `Document` handle on a task and reports
  `Document.delete`; a user who denied `Task.delete` is not protected. The analysis is
  correct about the SDK object; the policy model needs a rule. Recommended: evaluate a
  policy on a declared method against every receiver that inherits it (the table's
  `declaredIn`), so denying `Task.delete` requires also deciding `Document.delete`,
  or have the backend refuse the mismatched handle.
- **Q5. What is free?** Recommended: a member is free when it is synchronous and does
  not return a stream (`byId`, `webUrl`, `toMention`, `canvas()`, `version(n)`),
  verified by the differential test. The alternative is an explicit `@local` tag on
  each.
- **Q6. `unknown` and `any` results are treated as data.** Several results are typed
  `unknown` (`structuredCompletion`'s result, database cells, connected-app tool
  output). Recommended: accept, with the list of such members in the reviewed
  snapshot. The alternative makes them `Opaque`, which makes those methods useless.
- **Q7. Subclass exactness.** A value typed `Document` could be a `Task` at run time
  (`canvas.document` on a task's canvas is). Recommended: the generator proves
  exactness where the result is constructed (N11) and otherwise lists every subclass;
  for the three hierarchies that exist, review the generated sets by hand once.
- **Q8. Narrowing on a tag.** `if (hit.type === 'document')` does not narrow
  `hit.entity`, so cross-type search programs over-report (example 10). Recommended:
  ship without; add narrowing for table-declared tagged unions (the table keeps
  `oneOf` variants for this) if prompts from search programs turn out to be common.
- **Q9. Inference for empty starts.** `const out = []` and `let x = null` take their
  kind from first use (D8). Stricter alternative: require the annotation whenever the
  content is not data. Recommended: keep the inference; it is what the guides' own
  examples need.
- **Q10. The SDK's free exports.** `msg` (a tagged template) and `here` are imported
  from `@macro-inc/sdk` today and are unreachable here; example 4 uses `toMention()`
  instead. Recommended: accept that for v1; if agents miss `msg`, add a request-free
  `macro.msg(parts…)` to the SDK rather than an import form. Also undecided: accepting
  `import type { Task } from '@macro-inc/sdk'` as a no-op, since agents will write it
  out of habit. Recommended: reject with the message in section 7 and watch how often
  it fires.
- **Q11. `switch`.** Left out (D19). It is safe and typeable; it costs a production
  and a rule. Recommended: add it if E-SWITCH is frequent.
- **Q12. Reading data by a computed string key.** Refused (D20). A sound exception
  exists: `Object.hasOwn(o, k) ? o[k] : d`, recognized as a pattern. Recommended: not
  in v1; `Map` covers it.
- **Q13. Routine code steps are programs inside strings.**
  `macro.routines.create({ steps: [{ type: 'code', source: '…' }] })` stores a program
  that runs later with SDK access. This analysis reports `routines.create` and cannot
  see into the string. Recommended: the routine host analyzes each code step with this
  analyzer when the routine is saved (it already type-checks it then), against the
  owner's policy, with a `StepContext` variant of K-CTX (`macro`, `run`, `trigger`,
  `steps`, `knobs`, where an entity knob's kind comes from its declared entity type).
  Until then, a policy should treat `routines.create` with a code step as `ask`.
- **Q14. One key for every connected-app tool.** `ConnectedTool.call(args)` is a single
  SDK method that runs any tool of any connected app. Recommended: leave it to the
  existing owner-approval hold for connected apps, and note in the policy UI that this
  key is coarse.
- **Q15. Semicolons.** Required (G1). Recommended: keep; implementing automatic
  semicolon insertion exactly is the largest single risk to "parsed the same way".
- **Q16. Regular expressions.** Included, validated with the `regress` crate, which
  may accept or reject a pattern V8 treats differently; either way the program fails
  before any SDK call. Recommended: keep them; the alternative sends every small text
  fix through `module`.
