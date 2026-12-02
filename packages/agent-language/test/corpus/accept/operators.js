// Every allowed binary, logical, unary and conditional operator.
const a = 7;
const b = 2;
const arith = a + b - (a * b) / b % 3 ** 2;
const cmp = [a === b, a !== b, a < b, a <= b, a > b, a >= b];
const logic = (a > b && b > 0) || !(a < b);
const nullish = null ?? "default";
const neg = -a;
const pos = +"3";
const kind = typeof a;
const pick = a > b ? "a" : b > a ? "b" : "same";
return { arith, cmp, logic, nullish, neg, pos, kind, pick };
