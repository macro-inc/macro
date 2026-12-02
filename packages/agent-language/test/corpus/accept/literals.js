// Literals: numbers in every non-legacy form, strings, booleans, null, undefined.
const nums = [0, 1.5, 0.5, 1e3, 0x1f, 0o17, 0b101, 1_000];
const strs = ["double", 'single', "esc\u0041\n"];
const flags = [true, false];
const nothing = [null, undefined];
const missing = undefined;
return { nums, strs, flags, nothing, missing: missing === undefined };
