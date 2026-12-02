// Optional member, optional computed access, and an optional chain ending in a data-method call statement.
const doc = JSON.parse('{"meta":{"tags":[" x "]},"items":[]}');
const firstTag = doc?.meta?.tags?.[0];
const missing = doc.nothing?.deeper?.value;
const key = "meta";
const viaComputed = doc?.[key]?.tags;
doc.items?.push("added");
const trimmed = doc.meta?.tags?.at(0)?.trim();
return { firstTag, missing, viaComputed, trimmed };
