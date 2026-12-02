// calls: channels.create, documents.systemSkills
const neverCalled = async (label) => {
  await macro.channels.create({ name: label.trim() });
};
return await macro.documents.systemSkills();
