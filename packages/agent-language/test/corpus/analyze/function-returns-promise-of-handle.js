// calls: Document.delete, tasks.create
const make = (title) => macro.tasks.create({ name: title });
await (await make("temp")).delete();
