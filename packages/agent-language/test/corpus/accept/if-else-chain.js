// if / else if / else, all with blocks.
const score = Number("42");
let label = "";
if (score > 90) {
  label = "high";
} else if (score > 40) {
  label = "medium";
} else {
  label = "low";
}
if (!label) {
  return null;
}
return label;
