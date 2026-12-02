// refuse: S6
const create = async (ns) => {
  await ns.create({ name: "x" });
};
await create(macro.tasks);
