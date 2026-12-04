/**
 * What a document embed of an artifact sets: its scene, its props, and
 * whether the card shows its header. They live in the document card's
 * `blockParams`, a flat string map saved with the card in the document, and
 * are never stored on the server:
 *
 * | Key     | Value                                                  |
 * | ------- | ------------------------------------------------------ |
 * | `scene` | The scene id to open; absent opens `index.html`.       |
 * | `props` | JSON object of prop name → string, number or boolean.  |
 * | `title` | `hidden` hides the card header; absent shows it.       |
 *
 * An entity prop's value is the entity's id. Keys other than these are kept.
 */

export type EmbedPropValue = string | number | boolean;

export type EmbedProps = Readonly<Record<string, EmbedPropValue>>;

export type EmbedSettings = {
  scene: string | undefined;
  props: EmbedProps;
  showTitle: boolean;
};

/** A prop the artifact's version declares for whoever embeds it. */
export type PropDeclaration =
  | { name: string; type: 'string' | 'number' | 'boolean' }
  | { name: string; type: 'entity'; entityType: string };

const SCENE_KEY = 'scene';
const PROPS_KEY = 'props';
const TITLE_KEY = 'title';
const TITLE_HIDDEN = 'hidden';

function isPropValue(value: unknown): value is EmbedPropValue {
  if (typeof value === 'number') return Number.isFinite(value);
  return typeof value === 'string' || typeof value === 'boolean';
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function decodeProps(json: string | undefined): EmbedProps {
  if (!json) return {};
  let parsed: unknown;
  try {
    parsed = JSON.parse(json);
  } catch {
    return {};
  }
  if (!isRecord(parsed)) return {};

  const props: Record<string, EmbedPropValue> = {};
  for (const [name, value] of Object.entries(parsed)) {
    if (isPropValue(value)) props[name] = value;
  }
  return props;
}

/** The embed settings a card's `blockParams` hold. */
export function decodeEmbedSettings(
  blockParams: Readonly<Record<string, string>> | undefined
): EmbedSettings {
  return {
    scene: blockParams?.[SCENE_KEY] || undefined,
    props: decodeProps(blockParams?.[PROPS_KEY]),
    showTitle: blockParams?.[TITLE_KEY] !== TITLE_HIDDEN,
  };
}

/**
 * `blockParams` holding `settings`, keeping any other key of `blockParams`.
 * Defaults are left out, so an embed that sets nothing stores nothing.
 */
export function encodeEmbedSettings(
  blockParams: Readonly<Record<string, string>> | undefined,
  settings: EmbedSettings
): Record<string, string> {
  const next: Record<string, string> = { ...blockParams };
  delete next[SCENE_KEY];
  delete next[PROPS_KEY];
  delete next[TITLE_KEY];

  if (settings.scene) next[SCENE_KEY] = settings.scene;
  if (Object.keys(settings.props).length > 0) {
    next[PROPS_KEY] = JSON.stringify(settings.props);
  }
  if (!settings.showTitle) next[TITLE_KEY] = TITLE_HIDDEN;
  return next;
}

/**
 * The props a version declares, from `declares.props` as the API sends it
 * (`{type: 'entity', entityType}` for an entity). A type this app does not
 * know is left out, so an embed never sets a prop it cannot validate.
 */
export function decodePropDeclarations(
  declared: Readonly<Record<string, unknown>> | undefined
): PropDeclaration[] {
  const declarations: PropDeclaration[] = [];
  for (const [name, declaration] of Object.entries(declared ?? {})) {
    if (!isRecord(declaration)) continue;

    const type = declaration.type;
    if (type === 'string' || type === 'number' || type === 'boolean') {
      declarations.push({ name, type });
    } else if (
      type === 'entity' &&
      typeof declaration.entityType === 'string' &&
      declaration.entityType
    ) {
      declarations.push({ name, type, entityType: declaration.entityType });
    }
  }
  return declarations;
}

function fitsDeclaration(
  declaration: PropDeclaration,
  value: EmbedPropValue
): boolean {
  switch (declaration.type) {
    case 'string':
      return typeof value === 'string';
    case 'number':
      return typeof value === 'number';
    case 'boolean':
      return typeof value === 'boolean';
    case 'entity':
      return typeof value === 'string' && value.trim() !== '';
  }
}

/**
 * The values the page gets as `macro.props`: only declared props, each of its
 * declared type. A value the version no longer declares, or declares as
 * another type, is dropped rather than passed to a page that does not expect it.
 */
export function propsForPage(
  declarations: readonly PropDeclaration[],
  values: EmbedProps
): EmbedProps {
  const props: Record<string, EmbedPropValue> = {};
  for (const declaration of declarations) {
    const value = values[declaration.name];
    if (value !== undefined && fitsDeclaration(declaration, value)) {
      props[declaration.name] = value;
    }
  }
  return props;
}

/** The scene to open: the embed's, while the version still has it. */
export function sceneForPage(
  scenes: readonly { id: string }[],
  scene: string | undefined
): string | undefined {
  if (scene === undefined) return undefined;
  return scenes.some((candidate) => candidate.id === scene) ? scene : undefined;
}
