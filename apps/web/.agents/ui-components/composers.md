# Composers, editors, and Lexical nodes

Read when building a composer, changing a Lexical editor or decorator node, or moving focus between an editor and other fields.

## Composer hosts

- **DO** mark a composer's root with `.portal-scope` (`EntityComposer.Root` does) so its menus and popovers mount inside its focus boundary: `Dropdown.Content portalScope="local"`, or a popover portal that mounts at the closest `.portal-scope`.
- **DO** pass `depth={1}` to `EntityComposer.Root` when it sits in a popover split or a dialog, so its menus open at depth 2 without recoloring the composer.
- **DO** use the shared composer controls: Send is `SendButton`, the microphone is `MicrophoneAction`, and Send, microphone, and attach are `icon-md`.

```tsx
<Dialog open={open()} onOpenChange={setOpen}>
  <EntityComposer.Root depth={1}>
    {/* title, property rows; their menus use portalScope="local" */}
  </EntityComposer.Root>
</Dialog>
```

## Bump the markdown version for node changes

- **DO** raise `MARKDOWN_VERSION_COUNTER` in `src/lib/core/component/LexicalMarkdown/version.ts` when you add a Lexical node or make a breaking change to one.
- **DO** add a `Version N - <Mon YYYY>. <change>` line to the comment above it: a major bump for a new node, a minor bump for a field change.

```ts
/*
 * …
 * Version 12.0 - <Mon YYYY>. Added FooNode: <what it stores>.
 * Version 12.1 - <Mon YYYY>. FooNode: optional `bar` field.
 */
export const MARKDOWN_VERSION_COUNTER = 12.1;
```

## Render decorators at their final height

Any decorator can appear in a channel message, and channels are a virtualized list anchored to the bottom, so a message that grows after it mounts makes the whole channel jump.

- **DO** reserve the box on first paint: known width and height or `aspect-ratio` for media, a fixed-height placeholder for anything fetched.
- **DO** render `MediaLoadingPlaceholder` (`kind`, `label`; a fixed `aspect-video` card) for an image or video until its dimensions are known.
- **DO** render heavy decorators through `LazyDecorator`, whose `placeholder` must match the rendered height.
- **DON'T** fetch or resolve something after mount that adds rows, previews, or expanded content unless its space is already reserved.
- Check: open a channel with the node in an older message, reload, and confirm the scroll position does not move while the node loads.

```tsx
<Show when={dimensionsKnown()} fallback={<MediaLoadingPlaceholder kind="video" label={mediaFileNameFromUrl(props.url)} />}>
  <video /* … */ />
</Show>

<LazyDecorator placeholder={<span class="h-6 …">{label()}</span>} render={liveAnswer} />
```

## Tag writes the user did not make

A decorator or plugin that writes on its own (a size it measured, a URL it resolved, data it loaded) must not move focus or the selection.
Lexical keeps a blurred editor's selection, and an untagged update writes it back into the page, pulling focus into the editor from a button, a menu, or the page body.

- **DO** tag such an update with `BACKGROUND_UPDATE_TAGS` from `@macro-inc/lexical-core`.
- **DO** write only when the value changed, never just because the node mounted.

```tsx
const labelChanged = !!nextLabel && nextLabel !== props.label;
if (!editor || !labelChanged) return; // ✅ write only on change
editor.update(() => { /* node.setLabel(nextLabel) */ }, {
  tag: BACKGROUND_UPDATE_TAGS,
  discrete: true,
});
```

## Move focus before moving the caret

Lexical is patched so an editor never writes its selection into the page while focus is in another text field (an input, a textarea, another contenteditable), unless `editor.focus()` asks.

- **DO** focus the target editor's root (or call `editor.focus()`) before or with the update that moves the caret into it, such as between a document's title and body.
- **DO** handle clicks on an editor's container with `focusEditorFromClick(editor)` (`@core/component/LexicalMarkdown/utils`): it skips `editor.focus()` when focus is already inside.

```ts
// ✅ focus the body, then select in it
documentEditor.getRootElement()?.focus({ preventScroll: true });
documentEditor.update($selectDocumentStart);
```
