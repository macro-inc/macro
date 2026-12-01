/** Handlebars is not bundled in the eval; a program that renders with it fails clearly. */
const Handlebars = {
  compile(): never {
    throw new Error('handlebars is unavailable in this eval');
  },
};
export default Handlebars;
