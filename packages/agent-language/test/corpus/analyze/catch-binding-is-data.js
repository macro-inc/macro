// calls: Document.delete, tasks.byId
try {
  await macro.tasks.byId("t-1").delete();
} catch (failure) {
  return `could not delete: ${failure.message}`;
}
return "deleted";
