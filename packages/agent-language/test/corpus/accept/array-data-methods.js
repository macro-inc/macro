// Every array data method from B2, callbacks as inline arrows (expression and block bodies).
const xs = [3, 1, 2];
const doubled = xs.map((x) => x * 2);
const odd = xs.filter((x) => x % 2 === 1);
const found = xs.find((x) => x > 1);
const idx = xs.findIndex((x) => x === 2);
const anyBig = xs.some((x) => x > 2);
const allPos = xs.every((x) => x > 0);
const pairs = xs.flatMap((x) => [x, x]);
const sum = xs.reduce((acc, x) => acc + x, 0);
const sorted = xs.slice(0).sort((a, b) => a - b);
let count = 0;
xs.forEach((x) => {
  count += x;
});
const nested = [[1], [2, [3]]].flat();
const rev = [1, 2].reverse();
const joined = xs.join("-");
xs.push(4);
const more = xs.concat([5]);
const has = xs.includes(4);
const where = xs.indexOf(4);
const last = xs.at(-1);
const part = xs.slice(1);
return { doubled, odd, found, idx, anyBig, allPos, pairs, sum, sorted, count, nested, rev, joined, more, has, where, last, part, size: xs.length };
