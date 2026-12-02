/** YAML, read with Bun's own parser. Pure, but `Bun.*` stays in the context. */
export const parseYaml = (text: string): unknown => Bun.YAML.parse(text);
