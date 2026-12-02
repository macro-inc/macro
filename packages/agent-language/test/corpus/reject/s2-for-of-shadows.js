// reject: S2
const id = "a";
for (const id of ["b"]) {
  JSON.parse(id);
}
