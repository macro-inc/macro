// refuse: B2
const ids = ["t-1"];
await Promise.all(ids.map((id) => id.delete()));
