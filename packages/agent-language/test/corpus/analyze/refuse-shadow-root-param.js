// refuse: S2
const go = async (macro) => {
  await macro.tasks.create({ name: "x" });
};
await go(1);
