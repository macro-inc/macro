// refuse: B2
const close = async (t) => {
  await t.delete();
};
await close("t-1");
