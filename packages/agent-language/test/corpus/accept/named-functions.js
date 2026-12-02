// Named functions: sync and async, expression and block bodies, no params, calling earlier functions.
const add = (a, b) => a + b;
const stamp = () => Date.now();
const describe = (n) => {
  const twice = add(n, n);
  return `n=${n} twice=${twice} at=${stamp()}`;
};
const load = async (id) => {
  const content = await macro.documents.byId(id).content();
  return describe(content.length);
};
const loadTwo = async (x, y) => [await load(x), await load(y)];
return await loadTwo("d-1", "d-2");
