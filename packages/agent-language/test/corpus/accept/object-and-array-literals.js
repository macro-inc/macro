// Object literals with identifier, string and shorthand keys, spread and a trailing comma; array spread.
const base = { a: 1, "b c": 2 };
const label = "n";
const merged = { ...base, label, "quoted-key": [1, 2, [3]], nested: { deep: true }, };
const arr = [...[1, 2], 3, ...Object.keys(base)];
const empty = [{}, []];
return { merged, arr, empty };
