# Design system

Read before styling any component, choosing colors or surfaces, or changing theme tokens.

Every bar and surface uses the same few controls and tokens, so a new surface looks right by construction.
Browse the components and their states at `/app/component/ui`.

## Style through props

- **DO** style controls only through their props (`variant`, `size`, `finish`, `fullWidth`); `class` only places them (margins, width, alignment) (FE-63).
- **DON'T** resize or recolor a control from a wrapper, for example with descendant selectors on Button.
- **DO** turn shared styling into a component with variant props (FE-30).
- **DON'T** hoist Tailwind class strings into exported constants (`const DAY_CELL_CLASS = '…'`); extract a component or inline the literal.
- **DO** style on the markup; add an `@utility` to `src/index.css` only for styles many components share (FE-32).

## Color tokens

The Tailwind palette is disabled (`--color-*: initial`), so a palette class such as `text-red-500` renders nothing.

- **DO** use semantic tokens: `text-ink`, `text-ink-muted`, `text-failure-ink`, `bg-selected`, `bg-surface`, `border-edge` (FE-25).
- **DON'T** mix component-local colors with `color-mix` or arbitrary values.
- **DO** shift lightness in OKLab: `oklab(from X calc(l ± n) a b)` (FE-72).
- **DON'T** use `oklch(from X … c h)` for a lightness shift: Chrome drops a near-neutral color's hue to 0deg, which paints pink.

```tsx
// ✅ semantic token; siblings spaced by the parent's gap
<div class="flex flex-col gap-2">
  <p>{t('create.taskTemplateDeleteBody')}</p>
  <p role="alert" class="text-sm text-failure-ink">{error()}</p>
</div>

// ❌ palette class renders nothing; child margin spaces siblings
<p class="mt-2 text-red-500">{error()}</p>
```

```css
/* ✅ */
--color-panel: oklab(from var(--theme-panel, var(--color-surface-1)) calc(l - 0.025) a b);
/* ❌ near-neutral hue drops to 0deg (pink) */
--color-panel: oklch(from var(--theme-panel, var(--color-surface-1)) calc(l - 0.025) c h);
```

## Theming

- **DO** define theme tokens in `src/index.css`: one `:root, [data-theme-light]` block of dark defaults, then one `[data-theme-light='true']` override; narrower conditions nest inside them.
- **DON'T** append separate border, Button, glass, or avatar theme blocks, or theme blocks in other files.
- **DO** use `@theme` only to register Tailwind tokens.
- **DO** apply runtime themes with `applyTheme(id)` from the theme feature, which writes the tokens; never set theme tokens from other code.
- **DO** keep control materials (Button fills, glass, edges) in `src/index.css`; JavaScript derives only accent text contrast and state-mix direction.
- **DO** reset materials at every theme marker so previews resolve locally.
- **DON'T** persist derived Button tokens in theme data.

## Surfaces

- **DO** float menus, popovers, editor panels, and floating toolbars on `menu-surface`, and open dialogs with `Dialog`, which owns `elevated-surface` (FE-67).
- **DON'T** hand-build an overlay from a fill, a border, and a shadow, or use the retired `bg-menu-glass`.
- **DO** pass `hideBorder` to a `Surface` or `Panel` and keep `rounded-xl bg-surface` on it.
- **DON'T** let a child fill reach the edge of an overlay or panel: it covers the dark bevel; the reply composer, mobile drawer, call controls, and fullscreen media are the exceptions.
- **DO** set background depth with `Layer`, `Panel`, or `Surface` `depth`, never a hand-picked surface token.

## Patterns

- [Control roles](control-roles.md): which component to use for each job.
- [Buttons](buttons.md): variants, sizes, finishes, and groups.
- [Bars and headers](bars-and-headers.md): desktop and touch header rows.
- [Tabs](tabs.md): view tabs, tab selectors, and their hotkeys.
- [Loading states](loading-states.md): skeletons, spinners, and progress.
- [Spacing](spacing.md): gaps, padding, and margins.
- [Selection](selection.md): selected rows and selection controls.
- [Avatars](avatars.md): people and group avatars.
- [UI copy](ui-copy.md): text, copy actions, and menu icons.
