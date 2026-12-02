// refuse: T5
try {
  throw macro.tasks.byId("t-1");
} catch (caught) {
  await caught.delete();
}
