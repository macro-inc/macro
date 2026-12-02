// Object patterns (identifier, string key, renamed), array patterns, and patterns in for-of.
const raw = '{"title":"Plan","tags":["a","b"],"owner-id":"u-1","count":3}';
const { title, tags, "owner-id": ownerId, count: total } = JSON.parse(raw);
const [first, second] = tags;
const { length } = tags;
for (const { id, score } of [{ id: "a", score: 1 }, { id: "b", score: 2 }]) {
  if (score > 1) {
    return `${title} ${first} ${second} ${ownerId} ${total} ${length} ${id}`;
  }
}
for (const [key, value] of Object.entries({ x: 1 })) {
  await macro.tasks.create({ name: `${key}=${value}` });
}
