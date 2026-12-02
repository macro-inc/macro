// refuse: T5
const [a, b] = await Promise.all([macro.tasks.create({ name: "a" }), macro.tasks.create({ name: "b" })]);
