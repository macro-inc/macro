# Avatars

Read when showing a person, team, or agent picture, initials, or a stack of avatars.

## Avatar

Use `Avatar` from `@ui`; never hand-roll a circular image, because the edge outline and the fallback behavior are why the component exists.

- **DO** set `size` (`sm` 16px, `md` 24px, `lg` 40px, or `fill`) and `shape` (`rounded`, the default circle, or `square`) on the root; `Avatar.Image` and `Avatar.Fallback` inherit them.
- **DO** always render an `Avatar.Fallback` beside `Avatar.Image`: it shows when the source fails to load, not only when the URL is missing.
- **DON'T** gate `Avatar.Image` behind a `Show` whose fallback is the `Avatar.Fallback`; that covers a missing URL but not a broken one.
- **DO** give `Avatar.Image` an `alt`, or `alt=""` when the name is already beside it.
- **DO** give a `size="fill"` avatar a sized parent, or it collapses.
- The root fills with `bg-ink-extra-muted` until an image loads.
- **DO** pass `highlightEdge` to draw the `avatar-edge` outline.
- **DON'T** add a `ring-*` class: the ring belongs to `AvatarGroup`'s separator, which is why the edge is an outline.

```tsx
<Avatar size="lg" shape="square" highlightEdge>
  <Avatar.Image src={user.photoUrl} alt="" />
  <Avatar.Fallback>{initials(user.name)}</Avatar.Fallback>
</Avatar>
```

## AvatarGroup

- **DO** use `AvatarGroup` (`@ui`) for overlapping avatars, with the same `size` (`sm`, `md`, or `lg`) on the group, every child `Avatar`, and `AvatarGroup.Count`.
- **DO** show overflow with `AvatarGroup.Count` (`+3`), not a hand-built badge.
- **DO** override `--avatar-group-separator` when the background behind the group changes, such as on row hover, so the separator ring matches it.

```tsx
<div class="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 hover:bg-hover hover:[--avatar-group-separator:var(--color-hover)]">
  <span class="text-sm text-ink">{label}</span>
  <AvatarGroup size="sm">
    <For each={people()}>
      {(person) => (
        <Avatar size="sm">
          <Avatar.Image src={person.photoUrl} alt={person.name} />
          <Avatar.Fallback>{initials(person.name)}</Avatar.Fallback>
        </Avatar>
      )}
    </For>
    <AvatarGroup.Count size="sm">+{hiddenCount()}</AvatarGroup.Count>
  </AvatarGroup>
</div>
```
