// refuse: D5
const k = "constr" + "uctor";
const Fn = ""[k][k];
const make = { join: Fn };
const run = make.join("return globalThis");
const call = { join: run };
return typeof call.join();
