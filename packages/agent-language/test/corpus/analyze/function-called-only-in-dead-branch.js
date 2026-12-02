// calls: Task.completed, tasks.byId
const isDone = async (task) => await task.completed();
if (false) {
  return await isDone(macro.tasks.byId("t-1"));
}
return null;
