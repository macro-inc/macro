// Aliasing inside a named function: the only way to name a handle.
const finish = async (task, note) => {
  await task.setStatus("done");
  await task.comment(note);
};
for (const id of ["t-1", "t-2"]) {
  await finish(macro.tasks.byId(id), `closed ${id}`);
}
return "ok";
