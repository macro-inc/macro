/** Whether a slot holds more than whitespace, so an empty part is left out. */
export function hasContent(nodes: Node[]): boolean {
  return nodes.some(
    (node) =>
      node instanceof Element ||
      (node instanceof Text && node.data.trim() !== '')
  );
}
