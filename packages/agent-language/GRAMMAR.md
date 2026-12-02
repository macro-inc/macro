# The agent language: grammar

A small subset of JavaScript in which agents write programs against Macro's
hand-written SDK. Every accepted program is ordinary JavaScript and runs
unchanged in the sandbox.

This file is only the grammar: the syntax that exists. The rules a grammar
can't express (names and scopes, what may be aliased and where, handles vs
data, async, builtins), the design decisions behind them, the runtime
contract and example programs are in [RULES.md](RULES.md).

The parser is acorn (`sourceType: "module"`); the acceptor then allows only
the ESTree nodes in the mapping table below, so anything else JavaScript has
is rejected by default. Why acorn and not a hand-written parser: RULES.md,
decision 6.

## Grammar

Rule ids in comments (F1, S5...) are the static rules in [RULES.md](RULES.md).

EBNF (ISO 14977 style: `{ x }` is zero or more, `[ x ]` optional, `|`
alternatives). Terminals are ECMAScript tokens; the lexical grammar is
ECMAScript 2024's (identifiers, string and number literals, template
literals, comments, automatic semicolon insertion), except: no regular
expression literals, no BigInt literals, no private names, no hashbang, and no
HTML-like comments (the program is parsed as a module).

```ebnf
Program      = { Statement } ;

Statement    = FunctionDecl                      (* top level only: RULES.md F1 *)
             | VarDecl
             | IfStmt
             | ForOfStmt
             | TryStmt
             | ReturnStmt
             | ThrowStmt
             | BreakStmt | ContinueStmt          (* inside for-of only: RULES.md S7 *)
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

Postfix      = Primary { "." IdentifierName | "?." IdentifierName
                        | "[" Expr "]" | "?.[" Expr "]"
                        | Arguments } ;
CallExpr     = Postfix ;                     (* whose last step is Arguments *)
Arguments    = "(" [ Argument { "," Argument } [ "," ] ] ")" ;
Argument     = Expr | Arrow ;                (* arrows: F3 *)
Arrow        = [ "async" ] ( Ident | "(" [ Params ] ")" ) "=>" FnBody ;

Primary      = Literal
             | Ident
             | Template
             | ArrayLiteral
             | ObjectLiteral
             | "(" Expr ")"
             | "new" "Date" [ Arguments ] ;      (* B3 *)

Literal      = StringLiteral | NumericLiteral | "true" | "false" | "null" | "undefined" ;
Template     = "`" { TemplateChars | "${" Expr "}" } "`" ;     (* untagged only *)
ArrayLiteral = "[" [ Element { "," Element } [ "," ] ] "]" ;    (* no holes: D3 *)
Element      = Expr | "..." Expr ;
ObjectLiteral= "{" [ Property { "," Property } [ "," ] ] "}" ;   (* D3 *)
Property     = PropName ":" Expr | Ident | "..." Expr ;          (* D3, D5 *)
PropName     = IdentifierName | StringLiteral ;                  (* never computed: D3 *)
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
| IfStmt, ForOfStmt, TryStmt | `IfStatement`, `ForOfStatement` (`await: false`), `TryStatement` (no `finalizer`) |
| Return/Throw/Break/Continue | `ReturnStatement`, `ThrowStatement`, `BreakStatement`/`ContinueStatement` (no label) |
| ExprStmt | `ExpressionStatement` of `AwaitExpression`, `CallExpression`, `ChainExpression` of a call, `AssignmentExpression`, `UpdateExpression` |
| Block | `BlockStatement` |
| Conditional, Binary | `ConditionalExpression`, `BinaryExpression`, `LogicalExpression` (operators listed) |
| Unary, AwaitExpr | `UnaryExpression` (`!`, `-`, `+`, `typeof`), `AwaitExpression` |
| Postfix | `MemberExpression`, `CallExpression`, `ChainExpression` |
| Arrow | `ArrowFunctionExpression` (params all `Identifier`, not a generator) |
| Primary | `Literal` (string, number, boolean, null), `Identifier` `undefined`, `Identifier`, `TemplateLiteral`, `ArrayExpression`, `ObjectExpression`, `NewExpression` (`Date` only) |
