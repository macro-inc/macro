/**
 * Writes the SDK's catalog of the artifact components from the element specs,
 * the one source the elements are built from:
 * `packages/sdk/src/entities/artifacts/components.ts`. Agents read it through
 * the SDK's documentation: the `@agent` overview with the artifacts guidance,
 * and each element's interface on request.
 *
 *   bun scripts/artifact-components/catalog.ts          write it
 *   bun scripts/artifact-components/catalog.ts --check  fail if it is stale
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { ELEMENT_SPECS } from '../../src/features/artifact-components/core/catalog';
import type { ElementSpec } from '../../src/features/artifact-components/core/element-spec';
import {
  attributeName,
  type PropertySpec,
} from '../../src/features/artifact-components/core/properties';

const SDK = resolve(dirname(import.meta.dir), '../../../packages/sdk');
const OUTPUT = resolve(SDK, 'src/entities/artifacts/components.ts');

/** `macro-date-picker` → `MacroDatePickerElement`. */
function interfaceName(tag: string): string {
  return `${tag
    .split('-')
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join('')}Element`;
}

/** TSDoc lines for `text`, with `*​/` kept from closing the comment. */
function docLines(text: string, indent = ''): string[] {
  return text
    .replaceAll('*/', '*\\/')
    .split('\n')
    .map((line) => `${indent} *${line ? ` ${line}` : ''}`);
}

function doc(text: string, indent = ''): string {
  return [`${indent}/**`, ...docLines(text, indent), `${indent} */`].join(
    '\n'
  );
}

function propertyType(spec: PropertySpec): string {
  if (spec.kind === 'boolean') return 'boolean';
  if (spec.kind === 'number') return 'number | undefined';
  if (spec.kind === 'json') return 'unknown';
  if (spec.values)
    return `${spec.values.map((value) => `'${value}'`).join(' | ')} | undefined`;
  return 'string | undefined';
}

function propertyDoc(name: string, spec: PropertySpec): string {
  const notes = [spec.description];
  if (spec.propertyOnly) notes.push('Property only: set it from script.');
  else notes.push(`Attribute \`${attributeName(name)}\`.`);
  if (spec.reflect)
    notes.push('The element writes it back when the person changes it.');
  return notes.join(' ');
}

function list(heading: string, entries: Record<string, string> | undefined) {
  if (!entries || !Object.keys(entries).length) return [];
  return [
    '',
    `${heading}:`,
    ...Object.entries(entries).map(
      ([name, text]) => `- ${name ? `\`${name}\`` : 'default'}: ${text}`
    ),
  ];
}

function elementInterface(spec: ElementSpec): string {
  const body = [
    `\`<${spec.tag}>\`: ${spec.summary}`,
    ...list('Slots', spec.slots),
    ...list('Events (bubbling, from the element)', spec.events),
    ...list('Methods', spec.methods),
    ...(spec.formAssociated
      ? [
          '',
          'Takes part in a `<form>` under its `name`, follows a disabled `<fieldset>` and resets with the form.',
        ]
      : []),
    '',
    '```html',
    spec.example,
    '```',
  ].join('\n');
  const members = Object.entries(spec.properties).map(
    ([name, property]) =>
      `${doc(propertyDoc(name, property), '  ')}\n  ${name}: ${propertyType(property)};`
  );
  const methods = Object.entries(spec.methods ?? {}).map(
    ([name, text]) => `${doc(text, '  ')}\n  ${name}(): void;`
  );
  // Extending `HTMLElement` makes the SDK's type check refuse a property
  // that would replace one every element has (`scroll`, `prefix`).
  return `${doc(body)}\nexport interface ${interfaceName(spec.tag)} extends HTMLElement {\n${[
    ...members,
    ...methods,
  ].join('\n')}\n}`;
}

/** A summary's first sentence: up to a stop followed by a capital. */
function firstSentence(summary: string): string {
  return summary.match(/^.*?[.!?](?=\s+[A-Z]|$)/s)?.[0] ?? summary;
}

const OVERVIEW = `Macro's components for artifact pages: the app's own controls, with its
look, keyboard behavior and accessibility, as HTML elements. Add
\`<script src="/__macro/components/1.js"></script>\` to \`<head>\` (after the
stylesheet link, if the page has one) and write the elements like any HTML;
they mix freely with the page's own markup, styles and scripts, and follow
the viewer's light or dark theme. Use them for controls (buttons, menus,
fields, dialogs); keep content and layout in plain HTML and the stylesheet's
classes.

Set an element's attributes in HTML (\`<macro-button variant="primary">\`) or
its properties from script (\`button.variant = 'primary'\`); boolean
attributes are present or absent. Content goes in as children: the default
slot, or \`slot="name"\` on a child for a named one. Listen for each element's
own events with \`addEventListener\`; a value-holding control's current value
is its \`value\` (or \`checked\`) property, and inside a \`<form>\` it submits
under its \`name\` (pages cannot submit forms, so read them with
\`new FormData(form)\`). The components get no access of their own: call
\`window.macro\` from your script for data, as usual.

Elements (read each one's interface, e.g. \`MacroButtonElement\`, for its
attributes, slots and events):
${ELEMENT_SPECS.map((spec) => `- \`<${spec.tag}>\`: ${firstSentence(spec.summary)}`).join('\n')}

\`\`\`html
<script src="/__macro/components/1.js"></script>
<form id="invite" class="stack">
  <macro-text-field name="email" label="Email" type="email"></macro-text-field>
  <macro-select name="role" label="Role" value="member">
    <option value="member">Member</option>
    <option value="admin">Admin</option>
  </macro-select>
  <macro-button id="send" variant="primary">Invite</macro-button>
</form>
<script>
  document.querySelector('#send').addEventListener('click', () => {
    const data = new FormData(document.querySelector('#invite'));
    console.log(data.get('email'), data.get('role'));
  });
</script>
\`\`\``;

function catalog(): string {
  const tags = ELEMENT_SPECS.map(
    (spec) => `  '${spec.tag}': ${interfaceName(spec.tag)};`
  ).join('\n');
  return `// Generated by apps/web/scripts/artifact-components/catalog.ts from the
// element specs in apps/web/src/features/artifact-components; do not edit.

${ELEMENT_SPECS.map(elementInterface).join('\n\n')}

/**
 * Every element \`/__macro/components/1.js\` defines, by tag.
 *
 * @agent
${docLines(OVERVIEW).join('\n')}
 */
export interface ArtifactComponents {
${tags}
}
`;
}

function format(source: string): string {
  const result = Bun.spawnSync(
    ['bunx', 'biome', 'format', `--stdin-file-path=${OUTPUT}`],
    { cwd: SDK, stdin: new TextEncoder().encode(source) }
  );
  if (result.exitCode !== 0)
    throw new Error(`biome format failed: ${result.stderr.toString()}`);
  return result.stdout.toString();
}

const output = format(catalog());
if (process.argv.includes('--check')) {
  if (readFileSync(OUTPUT, 'utf8') !== output)
    throw new Error(
      'packages/sdk/src/entities/artifacts/components.ts is stale: run `bun run gen-artifact-components` in apps/web'
    );
} else {
  writeFileSync(OUTPUT, output);
}
