// reject: B1
const s = JSON.stringify({ a: 1 }, (k, v) => v);
