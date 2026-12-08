# UI components

Read before building or changing any component, or composing a screen from `@ui` parts.

## Use the shared components

- **DO** build every button, dialog, menu, input, and tooltip from `@ui` (FE-53); browse them at `/app/component/ui`.
- **DO** add a missing primitive to `@ui` with a gallery page and tests instead of writing a one-off in a feature.
- **DO** import the `@ui` wrapper (`import { Dropdown } from '@ui'`) over `@kobalte/core`; use Kobalte directly only where `@ui` has no wrapper, such as `@kobalte/core/popover` (FE-40).
- **DO** merge classes with `cn` from `@ui/utils/classname`; never `twMerge` or `clsx` (FE-40).
- **DON'T** add `cursor-pointer` (FE-27).
- **DON'T** use the native `title` attribute for hints: a truncated or collapsed control gets a `Tooltip` or popover, one hint surface per target, never repeating visible text (FE-24).
- **DO** rotate a disclosure caret 180° so it points down when expanded (FE-23).
- **DO** show a pending or permission-gated action as a dimmed copy of the real UI with inline accept and reject controls, never a placeholder icon (FE-22).

## Compose, don't configure

The use-case component fetches and mutates; the parts it renders take values and callbacks (FE-26).

- **DO** keep reusable parts small and query-free.
- **DO** scope a context to one subtree with one owner: `Message.Content` reads `useMessage()`, which only `Message` provides.
- **DON'T** make a composed primitive depend on a use-case context: the view reads the context and hands the primitive plain props, so the primitive works anywhere.
- **DO** pass `children` or JSX slots when the parent passes no data; reserve render props for parts that need data from their parent.
- **DO** build a surface shared by a block and a view as a provider plus parts, with one context per compound component.

```tsx
// ✅ the use-case view owns the context; ComposeRecipientInput wraps
// RecipientSelector and takes props only, so it works without a compose session
const ctx = useCompose();
const recipientSelector = (field: RecipientFieldId) => (
  <ComposeRecipientInput
    options={ctx.recipientOptions}
    selectedOptions={ctx.recipients()[field]}
    setSelectedOptions={(next) => ctx.setRecipients(field, next)}
  />
);

// ❌ ComposeRecipientInput calls useCompose() itself and breaks outside the composer
```

## Desktop and mobile

- **DO** land a change in the desktop view unless the task says otherwise (FE-54).
- **DO** ask how a change should behave on mobile unless the answer is obvious.
- **DO** remember that a desktop feature does not exist on mobile until it is added to the feature's `views/mobile/`; share the parts so both views compose them.
- **DON'T** change `views/mobile/` as a side effect of desktop work.

## Patterns

- [Primitives](primitives.md): adding or porting an `@ui` component, its gallery page, `Input` and `InputGroup`.
- [Menus](menus.md): dropdowns, context menus, multiselect filters, submenus.
- [Popovers](popovers.md): popovers, tooltips, and hover cards.
- [Layer depth](layer-depth.md): `Layer`, `MenuLayer`, `LayerScope`, and surface depth.
- [Dialogs](dialogs.md): dialogs, confirmations, and dialogs opened from menus or commands.
- [Toasts](toasts.md): notifications.
- [Composers](composers.md): composers, editors, and Lexical decorator nodes.
