// refuse: T4
const ids = ["a", "b"];
ids.map((id) => {
  if (id) {
    return macro.tasks.byId(id).delete();
  }
});
