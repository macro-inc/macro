import ts from "typescript";
// Enum reverse lookup uses aliases (FirstStatement, FirstLiteralToken, ...).
// Preserve the first descriptive declaration, never range markers.
const names: Record<number, string> = {};
for (const [name, value] of Object.entries(ts.SyntaxKind)) {
  if (typeof value === "number" && !/^(First|Last|Count)/.test(name)) {
    names[value] ??= name;
  }
}
await Deno.writeTextFile(
  new URL("../syntax-kinds.json", import.meta.url),
  JSON.stringify(names, null, 2) + "\n",
);
