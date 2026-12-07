import { SLOT_ATTRIBUTE, UI_ATTRIBUTE } from '../core/markers';

/**
 * The viewer's theme, from the page to the elements. The artifact runtime
 * puts the frame tokens on the page's root
 * (`features/theme/utils/frame-theme.ts`); each element takes every token the
 * page has as it is (`inherit`), and the app's inputs derived from them, so
 * the components follow the page's theme as it changes. A token the page
 * lacks keeps the design system's own value for the light or dark theme, so a
 * missing one never leaves a control without its frame.
 */
const PAGE_TOKENS = [
  '--color-surface',
  '--color-page',
  '--color-panel',
  '--color-dialog',
  '--color-ink',
  '--color-ink-muted',
  '--color-ink-subtle',
  '--color-ink-placeholder',
  '--color-ink-disabled',
  '--color-edge',
  '--color-edge-muted',
  '--color-edge-frame',
  '--color-edge-button',
  '--color-control',
  '--color-accent',
  '--color-accent-contrast',
  '--color-hover',
  '--color-active',
  '--color-selected',
  '--color-link',
  '--color-success',
  '--color-warning',
  '--color-failure',
  '--color-red',
  '--color-orange',
  '--color-amber',
  '--color-yellow',
  '--color-lime',
  '--color-green',
  '--color-teal',
  '--color-cyan',
  '--color-blue',
  '--color-violet',
  '--color-purple',
  '--color-pink',
  '--color-task-status-not-started',
  '--color-task-status-in-progress',
  '--color-task-status-in-review',
  '--color-task-status-completed',
  '--color-task-status-canceled',
  '--color-priority-urgent',
  '--font-sans',
  '--font-mono',
];

/** The app's inputs each page token stands for. */
const DERIVED: Record<string, string[]> = {
  '--color-page': ['--color-surface-0'],
  '--color-panel': ['--color-surface-1'],
  '--color-dialog': [
    '--color-surface-2',
    '--color-surface-3',
    '--color-surface-4',
  ],
  '--color-ink': ['--color-content-0'],
  '--color-ink-muted': ['--color-content-1'],
  '--color-ink-subtle': ['--color-content-2'],
  '--color-ink-disabled': ['--color-content-3'],
  '--color-ink-placeholder': ['--color-content-4'],
};

// Repeated to outrank the design system's theme blocks, which define some of
// the same tokens on the elements from the app's inputs.
const SELECTOR = `[${UI_ATTRIBUTE}]`.repeat(3);

/** Every token the components' stylesheet sets, but the viewer's theme. */
export function componentTokens(stylesheet: string): string[] {
  const bridged = new Set([...PAGE_TOKENS, ...Object.values(DERIVED).flat()]);
  const names = stylesheet.matchAll(/(--[\w-]+)\s*:/g);
  return [...new Set([...names].map((match) => match[1] ?? ''))].filter(
    (name) => name !== '' && !bridged.has(name)
  );
}

/**
 * The stylesheet for the page's theme now: each element takes the viewer's
 * tokens the page has, and the page's own markup placed in an element takes
 * back the page's value of every other token the components set (a radius,
 * a text size), so it looks as it does outside. The page's own rules for
 * that markup still win.
 */
export function themeBridge(tokens: string[]): string {
  const style = getComputedStyle(document.documentElement);
  const present = PAGE_TOKENS.filter(
    (token) => style.getPropertyValue(token).trim() !== ''
  );
  const declarations = present.flatMap((token) => [
    `${token}:inherit`,
    ...(DERIVED[token] ?? []).map((input) => `${input}:var(${token})`),
  ]);
  if (present.includes('--color-ink'))
    declarations.push('color:var(--color-ink)');
  if (present.includes('--font-sans'))
    declarations.push('font-family:var(--font-sans)');
  const restored = tokens.map((token) => {
    const value = style.getPropertyValue(token).trim();
    return `${token}:${value === '' ? 'initial' : value}`;
  });
  return `@layer macro-components{${SELECTOR}{${declarations.join(';')}}:where([${SLOT_ATTRIBUTE}]){${restored.join(';')}}}`;
}
