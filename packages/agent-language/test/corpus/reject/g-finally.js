// reject: G
try {
  JSON.parse("1");
} catch (e) {
  JSON.parse("2");
} finally {
  JSON.parse("3");
}
