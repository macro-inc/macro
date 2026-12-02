// calls: Task.timeLogged, documents.systemSkills, tasks.byId, tasks.summaries
const [summaries, skills, logged] = await Promise.all([
  macro.tasks.summaries(),
  macro.documents.systemSkills(),
  macro.tasks.byId("t-1").timeLogged(),
]);
return { summaries, skills, logged };
