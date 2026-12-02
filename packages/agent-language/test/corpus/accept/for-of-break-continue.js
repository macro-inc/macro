// break and continue inside for-of bodies, including nested blocks and nested loops.
const items = ["a", "", "b", "stop", "c"];
const kept = [];
for (const item of items) {
  if (item === "") {
    continue;
  }
  if (item === "stop") {
    break;
  }
  for (const ch of item.split("")) {
    {
      if (ch === "z") {
        break;
      }
    }
    kept.push(ch);
  }
}
return kept.join("");
