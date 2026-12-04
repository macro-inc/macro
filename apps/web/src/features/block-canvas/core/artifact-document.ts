import type { ArtifactLibrary } from '@macro-inc/graphics/loro';
import editBridgeSource from './artifact-runtime/edit-bridge.js?raw';
import { stampSourcePaths } from './artifact-source-edit';
import {
  composeDesignComponentBody,
  DESIGN_COMPONENT_RUNTIME,
  disarmRefreshes,
  isDesignComponentSource,
  parseDesignComponent,
} from './design-component';
import {
  DECK_STYLE,
  DECK_STYLE_ATTRIBUTE,
  isSlideSource,
  SLIDE_BASE_CSS,
  SLIDE_RUNTIME,
  SLIDE_STILL_CSS,
} from './slide-document';

/** Web fonts come from one catalog: its stylesheets and the font files they name. */
const FONT_STYLES_ORIGIN = 'https://fonts.googleapis.com';
const FONT_FILES_ORIGIN = 'https://fonts.gstatic.com';

/**
 * The iframe's `sandbox` gives the document an opaque origin, so it cannot reach
 * Macro's cookies, storage or DOM. This policy keeps it off the network but for
 * two kinds of request: web fonts from the font catalog, and images from the
 * origins the host names, which are where Macro keeps uploaded images. Scripts
 * and styles must be inline, and nothing can be fetched, posted or framed.
 */
export const artifactCsp = (imageOrigins: readonly string[] = []) =>
  [
    "default-src 'none'",
    "script-src 'unsafe-inline'",
    `style-src 'unsafe-inline' ${FONT_STYLES_ORIGIN}`,
    ['img-src data: blob:', ...imageOrigins].join(' '),
    `font-src data: ${FONT_FILES_ORIGIN}`,
    'media-src data: blob:',
    "base-uri 'none'",
    "form-action 'none'",
    "frame-src 'none'",
  ].join('; ');

export const ARTIFACT_CSP = artifactCsp();

export const ARTIFACT_SANDBOX = 'allow-scripts';

const THEME_TOKENS = [
  '--color-panel',
  '--color-ink',
  '--color-ink-muted',
  '--color-accent',
  '--color-edge-muted',
];

/** Macro's resolved theme colors, for artifacts that want to match the app. */
export function artifactThemeTokens(element: Element): Record<string, string> {
  const style = getComputedStyle(element);
  return Object.fromEntries(
    THEME_TOKENS.map((token) => [token, style.getPropertyValue(token).trim()])
  );
}

/**
 * Focus inside a frame keeps keys from the host, so the host cannot exit or step
 * through a presentation. Forward the few it needs, unless the artifact handled
 * them or the user is typing. The host trusts these only as navigation.
 */
const KEY_BRIDGE = `addEventListener('keydown', function (event) {
  var escape = event.key === 'Escape';
  if (!escape && event.defaultPrevented) return;
  if (!escape && ['ArrowLeft', 'ArrowRight', ' ', 'PageUp', 'PageDown'].indexOf(event.key) === -1) return;
  var target = event.target;
  if (!escape && target.closest && target.closest('input,textarea,select,button,a,[contenteditable]')) return;
  parent.postMessage({ macroArtifactKey: event.key }, '*');
});`;

/** Bound cycles and fan-out between components. Expansion runs on the host's main
 * thread, and a peer can store entries past the authoring limit. */
const MAX_COMPONENT_EXPANSIONS = 500;
const MAX_EXPANDED_LENGTH = 2_000_000;

const entry = (
  entries: Readonly<Record<string, string>>,
  name: string | null
) =>
  name !== null && Object.hasOwn(entries, name) ? entries[name] : undefined;

/**
 * `<macro-component name="card">` becomes that component, with its children in
 * place of the component's `<slot>`. `<macro-style name="brand">` becomes a style
 * element. An unknown component keeps its children, and an unknown style is dropped.
 */
function expandLibrary(parsed: Document, library: ArtifactLibrary) {
  // One work list rather than re-querying after each expansion, which is quadratic.
  const pending = Array.from(parsed.querySelectorAll('macro-component'));
  let expansions = 0;
  let expandedLength = 0;
  while (pending.length) {
    const use = pending.pop()!;
    // Gone with a component that had no slot for it.
    if (!use.isConnected) continue;

    const source = entry(library.components, use.getAttribute('name'));
    expansions += 1;
    expandedLength += source?.length ?? 0;
    if (
      expansions > MAX_COMPONENT_EXPANSIONS ||
      expandedLength > MAX_EXPANDED_LENGTH
    ) {
      // Past the budget, keep what the remaining uses wrap without expanding them.
      use.replaceWith(...use.childNodes);
      continue;
    }

    const template = parsed.createElement('template');
    template.innerHTML = source ?? '<slot></slot>';
    const nested = template.content.querySelectorAll('macro-component');
    pending.push(...nested);
    template.content.querySelector('slot')?.replaceWith(...use.childNodes);
    use.replaceWith(template.content);
  }

  for (const use of parsed.querySelectorAll('macro-style')) {
    const source = entry(library.styles, use.getAttribute('name'));
    if (source === undefined) {
      use.remove();
      continue;
    }

    const style = parsed.createElement('style');
    style.textContent = source;
    use.replaceWith(style);
  }
}
/**
 * Tells the host that its own document, not some page navigated to, has loaded.
 * It runs before any artifact code and removes itself, keeping the token in a
 * closure, so the artifact cannot hand it to another page. An artifact that
 * navigates while parsing never reaches its own load, so it sends nothing.
 */
const loadMarker = (token: string) =>
  `(function (host, token) {
    addEventListener('load', function () {
      host.postMessage({ macroArtifactLoaded: token }, '*');
    });
  })(parent, ${JSON.stringify(token)});
  document.currentScript.remove();`;

export const isArtifactLoadMarker = (data: unknown, token: string) =>
  !!data &&
  typeof data === 'object' &&
  'macroArtifactLoaded' in data &&
  data.macroArtifactLoaded === token;

/**
 * An artifact names an uploaded image as `macro-static:<id>`, which holds in
 * every environment. `url` is where this one serves that image, and `sources`
 * are the policy sources that cover those addresses and nothing else.
 */
export interface ArtifactImages {
  url: (id: string) => string;
  sources: readonly string[];
}

export const STATIC_IMAGE_SCHEME = 'macro-static:';
const STATIC_IMAGE = /macro-static:([A-Za-z0-9_-]{1,128})/g;

/** The reference an artifact uses for the uploaded image with this id. */
export const staticImageReference = (id: string) =>
  `${STATIC_IMAGE_SCHEME}${id}`;

const withImages = (document: string, images: ArtifactImages | undefined) =>
  images
    ? document.replace(STATIC_IMAGE, (_, id: string) => images.url(id))
    : document;

/** What an artifact's document depends on beyond its own source. */
export interface ArtifactDocumentContext {
  /** The source of the artifact that other components import by this name. */
  component?: (name: string) => string | undefined;
  /** Uploaded images, beside embedded ones. */
  images?: ArtifactImages;
  /** Show the finished look: no arrival animation, every fragment revealed. */
  still?: boolean;
  /**
   * Let the person pick and retype elements. Messages from the editing script
   * carry this token, which the artifact's own scripts cannot read.
   */
  editToken?: string;
}

/** The editing script for one document. It runs before the artifact's own. */
export const editBridge = (token: string, kind: ArtifactKind) =>
  editBridgeSource
    .replace('__MACRO_EDIT_TOKEN__', JSON.stringify(token))
    .replace('__MACRO_EDIT_KIND__', JSON.stringify(kind));

export const isArtifactEditMessage = (
  data: unknown,
  token: string
): data is Record<string, unknown> =>
  !!data &&
  typeof data === 'object' &&
  'macroEdit' in data &&
  data.macroEdit === token;

export type ArtifactKind = 'slide' | 'component' | 'page';

export function artifactKind(html: string): ArtifactKind {
  if (isSlideSource(html)) return 'slide';
  if (isDesignComponentSource(html)) return 'component';
  return 'page';
}

/**
 * A page that uses the canvas's shared components or styles: the elements it
 * shows are not all in its source, so they cannot be found there by position.
 */
export const usesArtifactLibrary = (html: string) =>
  /<macro-(?:component|style)[\s>]/i.test(html);

const themeRule = (tokens: Record<string, string>) =>
  `:root{${Object.entries(tokens)
    .map(([token, value]) => `${token}:${value}`)
    .join(';')}}`;

/** A style or script as markup that cannot close its own element early. */
const inline = (tag: 'style' | 'script', content: string) =>
  `<${tag}>${content.replace(new RegExp(`</(${tag})`, 'gi'), '<\\/$1')}</${tag}>`;

/**
 * What every artifact document starts with: the policy, then the host's own
 * scripts, so that nothing in the artifact can run or load before they apply.
 */
const preamble = (
  tokens: Record<string, string>,
  loadToken: string,
  context: ArtifactDocumentContext,
  kind: ArtifactKind
) =>
  [
    `<meta http-equiv="Content-Security-Policy" content="${artifactCsp(context.images?.sources)}">`,
    '<meta charset="utf-8">',
    inline('style', themeRule(tokens)),
    inline('script', loadMarker(loadToken)),
    inline('script', KEY_BRIDGE),
    context.editToken
      ? inline('script', editBridge(context.editToken, kind))
      : '',
  ].join('');

/**
 * A slide is one `<section>` laid out on the deck's page size, under the slide
 * format's defaults and then the deck's shared style.
 */
function composeSlide(
  html: string,
  library: ArtifactLibrary,
  head: string,
  context: ArtifactDocumentContext
) {
  // Reparsed so that markup after the section cannot fall outside the body.
  const template = document.createElement('template');
  template.innerHTML = html;
  const section = template.content.querySelector('section');
  // Before anything is disarmed, so the marks are the source's own places.
  if (context.editToken && section) stampSourcePaths(section);
  disarmRefreshes(template.content);
  const deckStyle = section?.getAttribute(DECK_STYLE_ATTRIBUTE) || DECK_STYLE;
  const deck = entry(library.styles, deckStyle) ?? '';
  const styles = [
    inline('style', SLIDE_BASE_CSS),
    // Its own element: the deck's font imports must come first in a sheet.
    inline('style', deck),
    context.still ? inline('style', SLIDE_STILL_CSS) : '',
  ].join('');

  const still = context.still ? ' data-still' : '';

  return `<!doctype html><html${still}><head>${head}${styles}</head><body>${template.innerHTML}${inline('script', SLIDE_RUNTIME)}</body></html>`;
}

/** A design component and what it imports, rendered by the component runtime. */
function composeComponent(
  html: string,
  head: string,
  context: ArtifactDocumentContext
) {
  const root = parseDesignComponent(html);
  if (!root) return undefined;

  const body = composeDesignComponentBody(
    root,
    context.component ?? (() => undefined)
  );
  return `<!doctype html><html><head>${head}${inline('script', DESIGN_COMPONENT_RUNTIME)}</head><body>${body}</body></html>`;
}

/** Build the srcdoc. The parser never runs scripts, and the policy is parsed
 * first so that nothing in the artifact can run or load before it applies. */
export function composeArtifactDocument(
  html: string,
  tokens: Record<string, string>,
  library: ArtifactLibrary,
  loadToken: string,
  context: ArtifactDocumentContext = {}
): string {
  return withImages(
    composeByKind(html, tokens, library, loadToken, context),
    context.images
  );
}

function composeByKind(
  html: string,
  tokens: Record<string, string>,
  library: ArtifactLibrary,
  loadToken: string,
  context: ArtifactDocumentContext
): string {
  const kind = artifactKind(html);
  if (kind === 'slide')
    return composeSlide(
      html,
      library,
      preamble(tokens, loadToken, context, kind),
      context
    );

  if (kind === 'component') {
    const composed = composeComponent(
      html,
      preamble(tokens, loadToken, context, kind),
      context
    );
    if (composed) return composed;
  }

  const parsed = new DOMParser().parseFromString(html, 'text/html');
  if (context.editToken) stampSourcePaths(parsed.body);
  expandLibrary(parsed, library);

  disarmRefreshes(parsed);

  const theme = parsed.createElement('style');
  theme.textContent = themeRule(tokens);

  const policy = parsed.createElement('meta');
  policy.httpEquiv = 'Content-Security-Policy';
  policy.content = artifactCsp(context.images?.sources);

  const marker = parsed.createElement('script');
  marker.textContent = loadMarker(loadToken);

  const bridge = parsed.createElement('script');
  bridge.textContent = KEY_BRIDGE;

  parsed.head.prepend(policy, theme, marker, bridge);
  if (context.editToken) {
    const editing = parsed.createElement('script');
    editing.textContent = editBridge(context.editToken, 'page');
    bridge.after(editing);
  }
  return `<!doctype html>${parsed.documentElement.outerHTML}`;
}
