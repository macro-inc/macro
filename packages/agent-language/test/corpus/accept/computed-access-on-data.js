// Computed access on data may reach constructor: the result is inert data that nothing can call (decision 5).
const key = "con" + "structor";
const plain = {};
const reached = plain[key];
const deeper = reached[key];
const k2 = "proto" + "type";
return [typeof reached, typeof deeper, typeof plain[k2]];
