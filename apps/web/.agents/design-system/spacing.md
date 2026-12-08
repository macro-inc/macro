# Spacing

Read when laying out related elements: a stack of text, a form, a row of actions, or a header.

## Containers space their children

Group what belongs together in one container and space it with that container's `gap` and padding; margin only places a component against its surroundings (FE-74).

- **DO** put related elements in one flex or grid container and space them with `gap-*`.
- **DO** pad the container (`p-*`, `px-*`) instead of giving its first or last child a margin.
- **DON'T** space siblings with child margins (`mt-2`, `mb-4`): when a sibling is conditional, its margin stays or vanishes with it and the rhythm breaks.
- **DO** use margin to push a component against its surroundings, such as `ml-auto` on a header's actions row.
- **DO** let a shared component's own layout (a `Card.Footer`, a `Dropdown.Group`, a `Dialog.Footer`) space its children; add only alignment classes to it.

```tsx
// ✅ one container, spaced by gap; a conditional error needs no margin
<div class="flex flex-col gap-2">
  <p>{t('create.taskTemplateDeleteBody')}</p>
  <Show when={error()}>
    <p role="alert" class="text-sm text-failure-ink">{error()}</p>
  </Show>
</div>

// ❌ the child carries the spacing
<p>{t('create.taskTemplateDeleteBody')}</p>
<p role="alert" class="mt-2 text-sm text-failure-ink">{error()}</p>
```

## Common rhythms

- Header islands sit 8px apart (`gap-2`, `touch:gap-1`), with `ml-auto` pushing the actions group to the right.
- Rows of Buttons use `flex gap-2`.
- Dialog forms use `grid gap-4` inside a padded body (`p-5`).
- Menu groups and rows keep the padding `Dropdown.Group` and `Dropdown.Item` already have; don't add your own.

```tsx
<div class="flex items-center gap-2">
  <Tabs aria-label={t('channel.sections')} size="sm" options={tabs()} value={tab()} onChange={setTab} />
  <div class="ml-auto flex shrink-0 items-center gap-2 touch:gap-1">
    <HeaderActionGroup label={t('channel.share')}>{/* … */}</HeaderActionGroup>
    <HeaderActionGroup label={t('channel.navigation')}>{/* … */}</HeaderActionGroup>
  </div>
</div>
```
