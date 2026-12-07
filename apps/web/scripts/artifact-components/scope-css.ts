import {
  type CustomAtRules,
  type Declaration,
  type Selector,
  type SelectorComponent,
  type Targets,
  transform,
  type Visitor,
} from 'lightningcss';

/**
 * Turns the app's compiled design system into a stylesheet an artifact page
 * can carry beside its own HTML: every rule reaches only what the elements
 * render, never the page's markup, and never the page's own nodes placed in
 * an element (its slots).
 *
 * - The document's own selectors (`html`, `:root`, `:host`) name the
 *   elements instead (`[data-macro-ui]`): tokens, base type and theme blocks
 *   apply on each element and the portal root. Rules for `body` are dropped.
 * - A theme block (`[data-theme-light…]`) applies on the elements, which carry
 *   the attribute.
 * - Every other rule gets a condition on its subject: inside an element, and
 *   not inside a slot unless inside an element placed in that slot (three
 *   levels deep). The condition is in `:where()`, so specificity is the app's.
 * - Everything sits in the `macro-components` cascade layer, below every rule
 *   the page writes, with a first sublayer that reverts what other author
 *   styles (Macro's page stylesheet) set on the elements' parts.
 *
 * Only selectors that browsers at the app's floor support are emitted: no
 * `@scope`, no nesting.
 */

const UI = 'data-macro-ui';
const SLOT = 'data-macro-slot';
const NESTED_LEVELS = 2;

/** The subject condition, as selector text. */
export function ownedCondition(): string {
  const levels = Array.from({ length: NESTED_LEVELS }, (_, depth) => {
    const within = [
      `[${UI}]`,
      ...Array.from({ length: depth }, () => `[${SLOT}] [${UI}]`),
    ].join(' ');
    return `:is(${within} *):not(${within} [${SLOT}], ${within} [${SLOT}] *)`;
  });
  return `:where(${levels.join(', ')})`;
}

const UI_ATTRIBUTE: SelectorComponent = {
  type: 'attribute',
  name: UI,
};

function isDocumentComponent(component: SelectorComponent) {
  if (component.type === 'type') return component.name === 'html';
  if (component.type !== 'pseudo-class') return false;
  return component.kind === 'root' || component.kind === 'host';
}

function isUiAttribute(component: SelectorComponent) {
  return component.type === 'attribute' && component.name === UI;
}

function isBody(component: SelectorComponent) {
  return component.type === 'type' && component.name === 'body';
}

function isThemeAttribute(component: SelectorComponent) {
  return (
    component.type === 'attribute' && component.name === 'data-theme-light'
  );
}

/** `html` and `:root` inside `:where()`, `:is()` and `:not()` name the
 * elements too, as in the `touch:` and `keyboard:` variants. */
function renameDocument(selector: Selector): Selector {
  return selector.map((component) => {
    if (isDocumentComponent(component)) return UI_ATTRIBUTE;
    if (component.type !== 'pseudo-class') return component;
    if (
      component.kind === 'where' ||
      component.kind === 'is' ||
      component.kind === 'not'
    ) {
      return { ...component, selectors: component.selectors.map(renameDocument) };
    }
    return component;
  });
}

/** Index after the subject compound's last component that is not a
 * pseudo-element (where the condition goes). */
function subjectInsertion(selector: Selector): number {
  let index = selector.length;
  while (index > 0) {
    const component = selector[index - 1];
    if (component.type === 'combinator') break;
    if (component.type !== 'pseudo-element') break;
    index -= 1;
  }
  return index;
}

function subjectStart(selector: Selector): number {
  for (let index = selector.length - 1; index >= 0; index -= 1)
    if (selector[index].type === 'combinator') return index + 1;
  return 0;
}

type Scoped =
  | { kind: 'dropped' }
  | { kind: 'document'; selector: Selector }
  | { kind: 'owned'; selector: Selector };

function scopeSelector(
  selector: Selector,
  condition: SelectorComponent
): Scoped {
  if (selector.some(isBody)) return { kind: 'dropped' };
  const renamed = renameDocument(selector);
  const start = subjectStart(selector);
  const subject = selector.slice(start);

  if (subject.some(isDocumentComponent))
    return { kind: 'document', selector: renamed };
  if (subject.some(isUiAttribute)) return { kind: 'document', selector };
  const at = subjectInsertion(renamed);
  if (subject.some(isThemeAttribute))
    return {
      kind: 'document',
      selector: [...renamed.slice(0, at), UI_ATTRIBUTE, ...renamed.slice(at)],
    };

  const insert: SelectorComponent[] =
    at > start ? [condition] : [{ type: 'universal' }, condition];
  return {
    kind: 'owned',
    selector: [...renamed.slice(0, at), ...insert, ...renamed.slice(at)],
  };
}

/** What a rule for the document may still set on each element: its tokens
 * and the type it inherits. Layout of the app's document (overflow, sizing,
 * the root font size) stays the page's. */
const DOCUMENT_PROPERTIES = new Set([
  'custom',
  'color',
  'color-scheme',
  'font-family',
  'font-feature-settings',
  'accent-color',
  '-webkit-font-smoothing',
  '-moz-osx-font-smoothing',
]);

function propertyName(declaration: Declaration): string {
  if (declaration.property === 'unparsed')
    return declaration.value.propertyId.property;
  return declaration.property;
}

/**
 * lightningcss 1.33 writes `var()` with `from: null` and `fallback: null`,
 * which it cannot read back; drop those keys so a rule it gave us can be
 * returned.
 */
function readable<Value>(value: Value): Value {
  if (Array.isArray(value)) return value.map(readable) as Value;
  if (value === null || typeof value !== 'object') return value;
  return Object.fromEntries(
    Object.entries(value)
      .filter(
        ([key, entry]) =>
          !(entry === null && (key === 'from' || key === 'fallback'))
      )
      .map(([key, entry]) => [key, readable(entry)])
  ) as Value;
}

/** The condition's parsed form, read back from lightningcss itself. */
function parseCondition(targets: Targets): SelectorComponent {
  let parsed: SelectorComponent | undefined;
  transform({
    filename: 'condition.css',
    code: Buffer.from(`*${ownedCondition()}{color:red}`),
    targets,
    visitor: {
      Selector(selector) {
        parsed = selector.find((component) => component.type !== 'universal');
      },
    },
  });
  if (!parsed) throw new Error('could not parse the scope condition');
  return parsed;
}

export function scopeStylesheet(css: string, targets: Targets): string {
  // First flatten nesting, so each rule's selector is a whole selector.
  const flat = transform({
    filename: 'components.css',
    code: Buffer.from(css),
    targets,
  }).code;

  const condition = parseCondition(targets);
  // Rules for the document are rebuilt whole, keeping only what the elements
  // may take from them. Every other rule keeps its declarations (lightningcss
  // cannot read all of them back from JavaScript) and only its selectors
  // change, in `Selector`, which also sees the rebuilt rules' selectors.
  const visitor: Visitor<CustomAtRules> = {
    Rule: {
      style(rule) {
        const scoped = rule.value.selectors.map((selector) =>
          scopeSelector(selector, condition)
        );
        if (scoped.every((entry) => entry.kind === 'owned')) return;
        const owned = rule.value.selectors.filter(
          (_, index) => scoped[index].kind === 'owned'
        );
        const documents = scoped.flatMap((entry) =>
          entry.kind === 'document' ? [entry.selector] : []
        );
        const keep = (declarations: Declaration[] | undefined) =>
          (declarations ?? []).filter((declaration) =>
            DOCUMENT_PROPERTIES.has(propertyName(declaration))
          );
        const { declarations } = rule.value;
        const kept = keep(declarations.declarations);
        const keptImportant = keep(declarations.importantDeclarations);
        const rules: (typeof rule)[] = [];
        if (owned.length > 0)
          rules.push({ ...rule, value: { ...rule.value, selectors: owned } });
        if (documents.length > 0 && kept.length + keptImportant.length > 0)
          rules.push({
            ...rule,
            value: {
              ...rule.value,
              selectors: documents,
              declarations: {
                declarations: kept,
                importantDeclarations: keptImportant,
              },
              rules: [],
            },
          });
        return readable(rules);
      },
    },
    Selector(selector) {
      const scoped = scopeSelector(selector, condition);
      if (scoped.kind === 'owned') return scoped.selector;
    },
  };
  const scoped = transform({
    filename: 'components.css',
    code: flat,
    targets,
    minify: true,
    visitor,
  }).code.toString();

  const reset = `*${ownedCondition()}:not(svg,svg *){all:revert}`;
  return `@layer macro-components{@layer reset{${reset}}${scoped}}`;
}
