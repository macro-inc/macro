// calls: tasks.summaries
const summaries = await macro.tasks.summaries();
const key = "con" + "structor";
const first = summaries[0];
const reached = summaries[key];
return [first?.title, typeof reached, summaries?.[1]];
