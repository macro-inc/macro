// throw of data, at top level and inside a named function.
const check = (ok) => {
  if (!ok) {
    throw { code: "not_done", message: "still open" };
  }
  return ok;
};
const status = await macro.tasks.byId("t-1").completed();
if (status === "never") {
  throw "unexpected status";
}
return check(true);
