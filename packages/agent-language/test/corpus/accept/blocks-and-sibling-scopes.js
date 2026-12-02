// Bare blocks; the same name declared in sibling scopes (never two in scope at once).
{
  const tmp = 1;
  await macro.tasks.byId("t-1").logTime(tmp);
}
{
  const tmp = 2;
  await macro.tasks.byId("t-2").logTime(tmp);
}
for (const id of ["a"]) {
  const tmp = id;
  await macro.tasks.byId(tmp).slug();
}
const ys = [1].map((v) => v + 1);
const zs = [2].map((v) => v * 2);
return [ys, zs];
