# Tree format for parser agreement

The differential tests compare the tree our parser builds with the tree
TypeScript's parser builds for the same accepted program (GRAMMAR.md 3.6, P1).
Both sides print their tree in this one text format and the strings must be
equal. The TypeScript side is the definition: it is a plain walk of
TypeScript's AST, so the Rust printer (`agent_language::ts_tree`) maps each of
its own nodes to the TypeScript node it corresponds to.

## The walk

Print the `SourceFile` node. A node prints as

```
(<SyntaxKind name> <payload>? <child>*)
```

with one space between parts and no other whitespace. `<SyntaxKind name>` is
`ts.SyntaxKind[node.kind]` (the enum's primary name, e.g. `Identifier`,
`CallExpression`, `PropertyAccessExpression`, `FirstStatement` is never used:
take the name from a fixed table keyed by number so aliases such as
`FirstStatement`/`VariableStatement` resolve to the descriptive name; the
TypeScript side commits that table). Children are the nodes visited by
`ts.forEachChild(node, …)`, in that order, after the erasure rules below.
`SourceFile` prints its statements only (its `EndOfFileToken` is dropped).

## Erasure (types are not part of the tree)

- Drop every type node (`ts.isTypeNode`), every `TypeParameterDeclaration`,
  every `typeArguments` entry, and every `QuestionToken` and
  `ExclamationToken` that marks a parameter or declaration as optional or
  definitely assigned.
- `AsExpression`, `NonNullExpression`, `SatisfiesExpression` and
  `TypeAssertionExpression` print as their expression child alone.
- Keep `ParenthesizedExpression`: both trees keep parentheses.

## Payloads

| Node | Payload |
| --- | --- |
| `Identifier` | its text, e.g. `(Identifier task)` |
| `PrivateIdentifier` | never accepted |
| `StringLiteral` | the cooked value as a JSON string: `(StringLiteral "a\nb")` |
| `NoSubstitutionTemplateLiteral`, `TemplateHead`, `TemplateMiddle`, `TemplateTail` | the cooked value as a JSON string |
| `NumericLiteral` | the value's IEEE-754 bits as 16 lowercase hex digits: `1` is `(NumericLiteral 3ff0000000000000)` |
| `RegularExpressionLiteral` | the full source text as a JSON string: `(RegularExpressionLiteral "/a+/g")` |
| `VariableDeclarationList` | `const` or `let`: `(VariableDeclarationList const (VariableDeclaration …))` |
| `PrefixUnaryExpression`, `PostfixUnaryExpression` | the operator text: `(PrefixUnaryExpression ! (Identifier x))` |

Token nodes that `forEachChild` visits print bare: `(PlusToken)`,
`(EqualsEqualsEqualsToken)`, `(QuestionDotToken)`, `(DotDotDotToken)`,
`(EqualsGreaterThanToken)`, `(AsteriskAsteriskToken)`. So do keyword nodes:
`(TrueKeyword)`, `(FalseKeyword)`, `(NullKeyword)`, and modifiers in
`node.modifiers` order: `(ExportKeyword)`, `(AsyncKeyword)`.

JSON strings use `JSON.stringify` escaping. Lone surrogates in a cooked
value print as `\udXXX` escapes, which `JSON.stringify` already does.

## Example

`export async function main({ macro }: CodeContext) { return { data: 1 }; }`
prints (one line; wrapped here):

```
(FunctionDeclaration (ExportKeyword) (AsyncKeyword) (Identifier main)
 (Parameter (ObjectBindingPattern (BindingElement (Identifier macro))))
 (Block (ReturnStatement (ObjectLiteralExpression
   (PropertyAssignment (Identifier data) (NumericLiteral 3ff0000000000000))))))
```

The source file wraps statements: `(SourceFile <statement>*)`.
