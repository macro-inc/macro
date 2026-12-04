import componentRuntime from './artifact-runtime/dc-runtime.js?raw';

export { componentRuntime as DESIGN_COMPONENT_RUNTIME };

/**
 * A design component is a page whose body is an `<x-dc>` template with
 * `{{holes}}`, conditionals, loops and imports of other components, beside a
 * logic class that supplies the template's values.
 */
export const isDesignComponentSource = (html: string) =>
  /<x-dc[\s>]/i.test(html);

/** Bounds on what one artboard can pull in through imports. */
const MAX_IMPORTED_COMPONENTS = 64;
const MAX_COMPOSED_LENGTH = 4_000_000;

const NAME_META = 'meta[name="dc-file"]';
const EMPTY_LOGIC = 'class Component extends DCLogic {}';

export interface DesignComponent {
  /** The name other components import it by; a file name without its extension. */
  name: string | undefined;
  title: string;
  /** The template: the inner HTML of `<x-dc>`. */
  template: string;
  /** The logic class source, which must define `Component`. */
  logic: string;
  /** Names of the components the template imports. */
  imports: string[];
  /** The size the component was designed at, when it says. */
  preview: { width: number; height: number } | undefined;
}

function previewSize(props: string | null) {
  if (!props) return undefined;

  try {
    const preview: unknown = JSON.parse(props)?.$preview;
    if (!preview || typeof preview !== 'object') return undefined;
    if (!('width' in preview) || !('height' in preview)) return undefined;

    const { width, height } = preview;
    if (typeof width !== 'number' || typeof height !== 'number')
      return undefined;
    return width > 0 && height > 0 ? { width, height } : undefined;
  } catch {
    return undefined;
  }
}

/**
 * A refresh would take the frame off its own document. The element stays,
 * inert, so editing still finds its siblings by position.
 */
export function disarmRefreshes(root: ParentNode) {
  for (const refresh of root.querySelectorAll('meta[http-equiv="refresh" i]'))
    refresh.removeAttribute('http-equiv');
}

/**
 * Text written straight into an element with a hole in it is produced by the
 * component's logic, so an editor must not offer to retype it in place.
 */
function markBoundText(root: Element) {
  for (const element of root.querySelectorAll('*')) {
    const bound = Array.from(element.childNodes).some(
      (node) =>
        node.nodeType === Node.TEXT_NODE && node.textContent?.includes('{{')
    );
    if (bound) element.setAttribute('data-dc-bound', '');
  }
}

/** Read a component's parts. The parser runs no script and loads nothing. */
export function parseDesignComponent(
  html: string
): DesignComponent | undefined {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const template = parsed.querySelector('x-dc');
  if (!template) return undefined;

  markBoundText(template);
  disarmRefreshes(template);
  const script = parsed.querySelector('script[data-dc-script]');
  const imports = Array.from(
    template.querySelectorAll('dc-import[name]'),
    (use) => use.getAttribute('name') ?? ''
  );

  return {
    name: parsed.querySelector(NAME_META)?.getAttribute('content') ?? undefined,
    title: parsed.title.trim(),
    template: template.innerHTML,
    logic: script?.textContent?.trim() || EMPTY_LOGIC,
    imports: [...new Set(imports)].filter(Boolean),
    preview: previewSize(script?.getAttribute('data-props') ?? null),
  };
}

/** The component under a new import name, which must be unique on its canvas. */
export function withDesignComponentName(html: string, name: string): string {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const meta = parsed.querySelector(NAME_META) ?? parsed.createElement('meta');
  meta.setAttribute('name', 'dc-file');
  meta.setAttribute('content', name);
  if (!meta.isConnected) parsed.head.prepend(meta);

  return `<!doctype html>\n${parsed.documentElement.outerHTML}`;
}

/**
 * The component's own import name and the imports it makes, renamed. An import
 * whose name is written by the logic is left as it is.
 */
export function withRenamedComponents(
  html: string,
  renames: ReadonlyMap<string, string>
): string {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const meta = parsed.querySelector(NAME_META);
  const own = meta?.getAttribute('content');
  const renamedOwn =
    own === null || own === undefined ? undefined : renames.get(own);
  if (meta && renamedOwn !== undefined)
    meta.setAttribute('content', renamedOwn);

  let changed = renamedOwn !== undefined;
  for (const use of parsed.querySelectorAll('x-dc dc-import[name]')) {
    const renamed = renames.get(use.getAttribute('name') ?? '');
    if (renamed === undefined) continue;
    use.setAttribute('name', renamed);
    changed = true;
  }
  return changed
    ? `<!doctype html>\n${parsed.documentElement.outerHTML}`
    : html;
}

/** Text as the value of a double-quoted HTML attribute. */
const attributeValue = (value: string) =>
  value.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

/** A string as a script literal that cannot end the script element holding it. */
const scriptLiteral = (value: string) =>
  JSON.stringify(value).replace(/</g, '\\u003c');

/**
 * Logic source inside a script element. Neither sequence can appear in valid
 * code outside a string, a comment or a regular expression, where the escaped
 * form means the same.
 */
const inlineLogic = (source: string) =>
  source.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--');

const definition = (name: string, component: DesignComponent) =>
  `<template data-dc-template="${attributeValue(name)}">${component.template}</template>
<script>__dc.define(${scriptLiteral(name)}, function (DCLogic) {
${inlineLogic(component.logic)}
return Component; });</script>`;

/** The name the root is registered under when it has none of its own. */
const ROOT_NAME = '$root';

/**
 * The body of a component's document: the root and every component it reaches
 * through imports as template and definition pairs, then the call that mounts
 * the root. An import that is missing or past the bounds is left out, and the
 * runtime renders nothing in its place.
 */
export function composeDesignComponentBody(
  root: DesignComponent,
  resolve: (name: string) => string | undefined
): string {
  const rootName = root.name ?? ROOT_NAME;
  const parts = [definition(rootName, root)];
  const seen = new Set([rootName]);
  const pending = [...root.imports];
  let length = parts[0].length;

  while (pending.length && seen.size <= MAX_IMPORTED_COMPONENTS) {
    const name = pending.pop()!;
    if (seen.has(name)) continue;
    seen.add(name);

    const source = resolve(name);
    const component = source ? parseDesignComponent(source) : undefined;
    if (!component) continue;

    const part = definition(name, component);
    length += part.length;
    if (length > MAX_COMPOSED_LENGTH) break;

    parts.push(part);
    pending.push(...component.imports);
  }

  parts.push(`<script>__dc.mount(${scriptLiteral(rootName)});</script>`);
  return parts.join('\n');
}
