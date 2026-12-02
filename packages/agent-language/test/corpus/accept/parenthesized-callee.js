// Parentheses around a callee or receiver do not change the AST (acorn drops them).
await (macro.tasks.create)({ name: "parens keep this" });
await (macro.tasks).create({ name: "parens on the namespace" });
const n = ("abc").toUpperCase();
return n;
