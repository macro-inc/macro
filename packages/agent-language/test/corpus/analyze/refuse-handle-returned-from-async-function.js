// refuse: T5
const fetchDoc = async () => await macro.documents.byTeamSlug("roadmap");
await (await fetchDoc()).rename("x");
