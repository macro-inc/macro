// reject: parse
for (const x of [1]) {
  [x].forEach((y) => {
    continue;
  });
}
