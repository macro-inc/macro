// Untagged templates: plain, nested, multi-line, with expressions.
const who = "world";
const n = 3;
const plain = `no substitutions`;
const nested = `outer ${`inner ${who}`} and ${n * 2}`;
const multi = `line one
line two ${who.toUpperCase()}`;
const quoted = "tab\tquote\" and 'single'";
return [plain, nested, multi, quoted].join("\n");
