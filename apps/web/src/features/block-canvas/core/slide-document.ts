import slideRuntime from './artifact-runtime/slide-runtime.js?raw';

/** The library style every slide of a deck shares. A canvas that has it is a deck. */
export const DECK_STYLE = 'deck';
/** Names another deck's style, for a slide of a second deck on the canvas. */
export const DECK_STYLE_ATTRIBUTE = 'data-deck-style';

export const SLIDE_SIZES = {
  '16:9': { width: 1920, height: 1080 },
  '4:3': { width: 1440, height: 1080 },
} as const;
export type SlideSize = keyof typeof SLIDE_SIZES;

/** A slide is one `<section>` and nothing else; comments may come before it. */
export const isSlideSource = (html: string) =>
  /^\s*(?:<!--[\s\S]*?-->\s*)*<section[\s>]/i.test(html);

/**
 * What a slide gets before the deck's own rules. Every selector is wrapped in
 * `:where()` so that any deck rule, even a bare tag selector, wins over it.
 *
 * Every element inside the slide is positioned: a pinned child then measures
 * from the box it sits in, and boxes paint in source order, which is how the
 * slide format defines both.
 */
export const SLIDE_BASE_CSS = `
html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; background: #ffffff; }
:where(body) { font-family: Inter, Arial, Helvetica, sans-serif; color: #1a1a1a; }
:where(section) { display: block; position: relative; box-sizing: border-box; width: 100%; height: 100%; overflow: hidden; background: #ffffff; }
:where(section *) { position: relative; }
:where(section[hidden]) { display: block; }
:where(h1, h2, h3, p) { margin: 0; }
:where(h1) { font-size: 96px; font-weight: 600; }
:where(h2) { font-size: 64px; font-weight: 600; }
:where(h3) { font-size: 44px; font-weight: 600; }
:where(p, li, td, th) { font-size: 32px; font-weight: 400; }
:where(th) { font-weight: 600; text-align: left; }
:where(table) { border-collapse: collapse; width: 100%; }
:where(td, th) { padding: 0.35em 0.6em; border-bottom: 1px solid color-mix(in srgb, currentColor 20%, transparent); }
:where(img) { display: block; }
:where(hr) { border: 0; border-top: 2px solid currentColor; margin: 0; }
aside { display: none !important; }
:where(x-shape) { display: block; background: currentColor; }
:where(x-shape[kind="rounded"]) { border-radius: 24px; }
:where(x-shape[kind="ellipse"]) { border-radius: 50%; }
:where(x-shape[kind="diamond"]) { clip-path: polygon(50% 0, 100% 50%, 50% 100%, 0 50%); }
:where(x-shape[kind="arrow-right"]) { clip-path: polygon(0 25%, 60% 25%, 60% 0, 100% 50%, 60% 100%, 60% 75%, 0 75%); }
:where(x-shape[kind="arrow-left"]) { clip-path: polygon(100% 25%, 40% 25%, 40% 0, 0 50%, 40% 100%, 40% 75%, 100% 75%); }
:where(x-shape[kind="arrow-down"]) { clip-path: polygon(25% 0, 75% 0, 75% 60%, 100% 60%, 50% 100%, 0 60%, 25% 60%); }
:where(x-shape[kind="arrow-up"]) { clip-path: polygon(25% 100%, 75% 100%, 75% 40%, 100% 40%, 50% 0, 0 40%, 25% 40%); }
:where(x-shape[kind="line"]) { height: 2px; }
:where(x-icon) { display: inline-block; width: 1em; height: 1em; vertical-align: -0.125em; }
:where(x-icon > svg) { display: block; width: 100%; height: 100%; }
:where(x-connector) { display: block; color: currentColor; }
:where(x-connector > svg) { position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none; }
:where(x-embed) { display: block; }
:where(.fragment) { opacity: 0; transition: opacity 300ms ease; }
:where(.fragment.visible) { opacity: 1; }
`;

/**
 * A still shows each slide's finished look: every fragment revealed and no
 * arrival animation. The editor, thumbnails and renders use it.
 */
export const SLIDE_STILL_CSS = `
*, *::before, *::after { animation: none !important; transition: none !important; }
`;

export { slideRuntime as SLIDE_RUNTIME };

/** The slide's `<section>` in a detached template, or undefined when malformed. */
export function parseSlide(html: string) {
  const template = document.createElement('template');
  template.innerHTML = html;
  const section = template.content.querySelector('section');
  return section ? { template, section } : undefined;
}

/** Speaker notes: the text of the slide's `<aside>`. */
export function slideNotes(html: string): string {
  return parseSlide(html)?.section.querySelector('aside')?.textContent ?? '';
}

/** The slide with its speaker notes replaced; empty notes remove the `<aside>`. */
export function withSlideNotes(html: string, notes: string): string {
  const parsed = parseSlide(html);
  if (!parsed) return html;

  const { template, section } = parsed;
  section.querySelector('aside')?.remove();
  if (notes.trim()) {
    const aside = document.createElement('aside');
    aside.textContent = notes;
    section.append(aside, '\n');
  }

  return template.innerHTML;
}

export const SLIDE_TRANSITIONS = ['none', 'fade', 'push', 'magic'] as const;
export type SlideTransition = (typeof SLIDE_TRANSITIONS)[number];

/** How the slide leaves when the presenter moves on. */
export function slideTransition(html: string): SlideTransition {
  const value = parseSlide(html)?.section.getAttribute('data-transition');
  return SLIDE_TRANSITIONS.find((name) => name === value) ?? 'none';
}

export function withSlideTransition(
  html: string,
  transition: SlideTransition
): string {
  const parsed = parseSlide(html);
  if (!parsed) return html;

  if (transition === 'none') parsed.section.removeAttribute('data-transition');
  else parsed.section.setAttribute('data-transition', transition);

  return parsed.template.innerHTML;
}

/**
 * How many steps a slide's fragments take, as the slide runtime counts them:
 * one per `data-fragment-index`, and one per fragment without one. Read from
 * the source, so a show knows before the slide's frame has loaded.
 */
export function slideFragmentSteps(html: string): number {
  if (!isSlideSource(html)) return 0;
  const parsed = parseSlide(html);
  if (!parsed) return 0;

  const indices = new Set<number>();
  let plain = 0;
  for (const element of parsed.template.content.querySelectorAll('.fragment')) {
    const index = Number.parseInt(
      element.getAttribute('data-fragment-index') ?? '',
      10
    );
    if (Number.isFinite(index)) indices.add(index);
    else plain += 1;
  }
  return indices.size + plain;
}

/** A slide's name in lists: its first heading, else its first line of text. */
export function slideTitle(html: string): string {
  const section = parseSlide(html)?.section;
  if (!section) return '';

  section.querySelector('aside')?.remove();
  const heading = section.querySelector('h1, h2, h3');
  const text = (heading ?? section).textContent ?? '';
  return text.replace(/\s+/g, ' ').trim().slice(0, 120);
}

const NEW_SLIDE_ID = /[^A-Za-z0-9_-]/g;

/** A slide like `html` under a new id: a copied slide keeps its classes. */
export function withSlideId(html: string, id: string): string {
  const parsed = parseSlide(html);
  if (!parsed) return html;

  parsed.section.id = id.replace(NEW_SLIDE_ID, '-').slice(0, 64);
  return parsed.template.innerHTML;
}

/** The library style the slide's deck keeps its look in. */
export function slideDeckStyle(html: string): string {
  return (
    parseSlide(html)?.section.getAttribute(DECK_STYLE_ATTRIBUTE) || DECK_STYLE
  );
}

/** The slide under the deck style `name`. */
export function withDeckStyle(html: string, name: string): string {
  if (slideDeckStyle(html) === name) return html;
  const parsed = parseSlide(html);
  if (!parsed) return html;

  if (name === DECK_STYLE) parsed.section.removeAttribute(DECK_STYLE_ATTRIBUTE);
  else parsed.section.setAttribute(DECK_STYLE_ATTRIBUTE, name);
  return parsed.template.innerHTML;
}

/**
 * The name a deck imported onto a canvas keeps its style under: a style there
 * that reads the same, else a name no style holds and no slide in `used` names,
 * so the slides already there keep their look. A slide names its deck style
 * whether or not the library holds it: slides added by hand name `deck`.
 */
export function deckStyleName(
  styles: Readonly<Record<string, string>>,
  style: string,
  used: readonly string[] = []
): string {
  const free = (name: string) =>
    Object.hasOwn(styles, name) ? styles[name] === style : !used.includes(name);
  if (free(DECK_STYLE)) return DECK_STYLE;
  let count = 2;
  while (!free(`${DECK_STYLE}-${count}`)) count += 1;
  return `${DECK_STYLE}-${count}`;
}
