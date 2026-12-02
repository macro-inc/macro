// Fan out over ids with a data .map whose arrow returns a promise.
const ids = ["d-1", "d-2"];
const texts = await Promise.all(ids.map((id) => macro.documents.byId(id).content()));
return texts.filter((t) => t.includes("TODO")).length;
