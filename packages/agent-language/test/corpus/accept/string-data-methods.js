// Every string data method from B2, with replaceAll's second argument a literal and a template.
const s = "  Hello, Agent  ";
const t = s.trim();
const parts = t.split(", ");
const suffix = "!";
return [
  t.at(0),
  t.concat("!"),
  t.includes("Agent"),
  t.indexOf("A"),
  t.slice(1, 3),
  t.length,
  s.trimStart(),
  s.trimEnd(),
  t.toLowerCase(),
  t.toUpperCase(),
  t.startsWith("He"),
  t.endsWith("nt"),
  t.replaceAll("l", "L"),
  t.replaceAll("o", `0${suffix}`),
  "7".padStart(3, "0"),
  "7".padEnd(3, "."),
  "ab".repeat(2),
  parts.length,
];
