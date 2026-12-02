// refuse: S6
const go = async (root) => {
  await root.tasks.create({ name: "x" });
};
await go(macro);
