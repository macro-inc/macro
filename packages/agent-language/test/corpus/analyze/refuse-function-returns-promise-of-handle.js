// refuse: T5
const make = (title) => macro.tasks.create({ name: title });
await (await make("temp")).delete();
