/**
 * A prompt file's text with each `{{name}}` replaced by its value, and the
 * file's final newline dropped. A placeholder without a value, or a value
 * the text has no place for, throws: a prompt never goes out half filled.
 */
export const fill = (
  text: string,
  values: Readonly<Record<string, string>> = {}
): string => {
  const used = new Set<string>();
  const filled = text.replace(/\{\{(\w+)\}\}/g, (_, name: string) => {
    const value = values[name];
    if (value === undefined)
      throw new Error(`prompt: no value for {{${name}}}`);
    used.add(name);
    return value;
  });
  const unused = Object.keys(values).filter((name) => !used.has(name));
  if (unused.length > 0)
    throw new Error(`prompt: no place for ${unused.join(', ')}`);
  return filled.replace(/\n$/, '');
};
