# Props, children, refs, and hooks

Read when writing a component that reads `props.children` more than once, spreads props, forwards a ref, or calls a context hook.

Solid compiles every JSX prop into a getter: reading `props.x` runs the expression the parent wrote, each time.
The rules below follow from that.

## Children

- **DO** resolve children once with `children(() => props.children)` when you read them more than once.
- **DON'T** read `props.children` in several places; each raw read can create the child components again.

```tsx
export function NotificationRowMenu(props: ParentProps<NotificationRowMenuProps>) {
  const card = children(() => props.children);
  const [menuOpen, setMenuOpen] = createSignal(false);
  // …
  return <>{/* … */}{card()}</>;
}
```

## Spreads and defaults

- **DO** omit a prop you want to leave unset.
- **DON'T** pass `prop={undefined}` to override a spread: `mergeProps` falls back to the spread's value, so `undefined` does not clear it.

```tsx
// ❌ `variant` still comes from `rest`
<Button {...rest} variant={undefined} />
// ✅ drop the key before spreading
const [, withoutVariant] = splitProps(rest, ['variant']);
<Button {...withoutVariant} />
```

## Refs

- **DO** forward an optional ref through a callback.
- **DON'T** bind `ref={props.ref}` directly: Solid assigns to the ref expression, and a prop is a getter-only property.

```tsx
<div ref={(element) => props.ref?.(element)} data-channel-thread-row>
```

## Hooks

- **DO** call hooks (`useX()`) in the component body and pass the result down.
- **DON'T** call a hook inside a JSX prop: `source={useX()}` becomes a getter, so the hook runs on every read of `props.source`.
- **DON'T** call a context hook from an event handler or after an `await`: it runs with no owner and cannot find the provider.

```tsx
// ❌ every props.updates read calls useTauri()
return <NativeAppPage updates={useTauri()} />;
// ✅ call once in the body, read the result in accessors
const tauri = useTauri();
const progress = createMemo(() => {
  const status = tauri?.bundleUpdateStatus();
  // …
});
```
