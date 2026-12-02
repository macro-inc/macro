// refuse: T1
const create = async (ns) => {
  await ns.create({ name: "x" });
};
await create(macro.tasks);
