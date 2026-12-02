// reject: F1
const outer = () => {
  const inner = () => 1;
  return 1;
};
