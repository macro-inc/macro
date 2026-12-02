// return at the top level ends the program, with and without a value.
const summaries = await macro.tasks.summaries();
if (summaries.length === 0) {
  return;
}
return summaries.length;
