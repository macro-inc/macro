// try/catch with a binding, and catch without one; no finally.
let result = "ok";
try {
  await macro.tasks.byId("t-1").setStatus("done");
} catch (err) {
  result = `failed: ${err.message}`;
}
try {
  JSON.parse("{not json");
} catch {
  result = result + " (parse failed)";
}
return result;
