# UI copy, copy actions, and menu icons

Read when writing interface text, adding a copy-to-clipboard action, or choosing the icon for a menu action.

## Interface text

- **DON'T** add explanatory sentences to the interface.
- **DO** show text only when the user wrote it or must see it: errors, counts, names.
- **DO** translate every string, including labels, tooltips, `aria-label`s, and toasts.

## Copy actions

How a copy confirms depends on whether its control stays on screen.

- **DO** make a copy item in a menu or action sheet (`Dropdown.CopyItem`, `CopyMenuItem`, `copyFromMenu`) copy and close like any other action, with no check and no toast; screen readers still hear "Copied".
- **DO** keep a menu row open only when the user needs its status.
- **DO** turn the icon of a copy control that stays on screen (`CopyButton`, or `createCopyState` with `CopyFeedback`) into the shared plain green check; it keeps its label and shows no toast.
- **DO** set `CopyButton`'s `copiedTooltip` only when the tooltip must show success text.
- **DO** confirm a keyboard-shortcut or command-menu copy, which leaves no control on screen, with a `Link copied to clipboard` toast.
- **DO** return the clipboard promise from the copy handler, resolving to `false` (or rejecting) when the copy fails; helpers report the failure and never show success.
- **DON'T** discard the copy promise with `void`.

```tsx
// stays on screen: the icon turns into a check
<CopyButton
  variant="ghost"
  size="icon-sm"
  aria-label={t('entityActions.copyLink')}
  icon={<LinkIcon class="size-4" />}
  onClick={() => copyLink(url())}
/>

// in a menu: copies and closes
<Dropdown.CopyItem icon={<LinkIcon class="size-4" />} onCopy={() => copyLink(url())}>
  {t('entityActions.copyLink')}
</Dropdown.CopyItem>

// a custom control that stays on screen
const { copy, copied } = createCopyState();
<button type="button" aria-label={t('pr.copyBranch')} onClick={() => fireAndForget(copy(copyBranch), 'pr-copy-branch')}>
  <CopyFeedback copied={copied()}>
    <GitBranchIcon class="size-4" />
  </CopyFeedback>
</button>
```

## Menu action icons

Each action takes one glyph, shared across header More menus, context menus, preview menus, and mobile action sheets.

- **DO** import the individual SVG; don't build a separate icon registry.
- **DO** show menu icons in the normal icon color; accent marks only an active state.
- **DO** describe the action, not the view that contains it.
- **DO** keep simple choice lists, such as mute durations, text-only.
- **DO** open the existing pickers for Change icon and Add tag inside submenus on desktop; other actions close the menu immediately without waiting.

| Action | Icon (`@icon/…`) |
| --- | --- |
| Move to folder / Remove from folder | `system/regular/folder.svg` |
| Rename | `system/regular/pencil-line.svg` |
| Edit | `system/regular/pencil-simple.svg` |
| Duplicate / Copy ID / Copy text or prompt | `system/regular/copy.svg` |
| Copy link, including external links | `system/regular/link.svg` |
| Copy branch name | `system/regular/git-branch.svg` |
| Share | `share.svg` |
| Download | `system/regular/download-simple.svg` |
| Delete / Trash | `system/regular/trash-simple.svg` |
| Discard draft | `system/regular/x-circle.svg` |
| Favorite / Unfavorite | `system/regular/star.svg` |
| Change icon | `system/regular/paint-brush.svg` |
| Add tag | `system/regular/tag.svg` |
| Add to project | `system/regular/cube.svg` |
| Open in new split | `system/regular/columns.svg` |
| Open in new tab / Open externally | `system/regular/arrow-square-out.svg` |
| Open in current split | `system/regular/arrow-right.svg` |
| Open fullscreen | `system/regular/arrows-out.svg` |
| Set status | `system/regular/task-in-progress.svg` (monochrome) |
| Set priority | `wide-priority-high.svg` (monochrome) |
| Mark done | `system/regular/check-circle.svg` |
| Mark not done | `system/regular/arrow-counter-clockwise.svg` |
| Mark read | `system/regular/envelope-open.svg` |
| Mark unread | `system/regular/envelope-dot.svg` |
| Mute notifications | `system/regular/bell-slash.svg` |
| Unmute notifications / Remind me | `system/regular/bell-simple.svg` |
| Sender to Signal | `system/regular/wave-sine.svg` |
| Sender to Noise | `system/regular/waveform.svg` |
| Block sender | `system/regular/prohibit.svg` |
| Ask Macro / Chat with Agent | `system/regular/sparkle.svg` |
| Stop a call's recording | `system/regular/stop.svg` |
| Resume a call's recording | `system/regular/play.svg` |

- Mute icons describe the offered action: the slashed bell for Mute, the plain bell for Unmute.
- Set status and Set priority triggers use their fixed glyphs in the inherited menu text color; selected values inside the pickers keep their status and priority colors.
- Mark unread's `envelope-dot` draws its dot in `currentColor` as part of the glyph, so it shows the unread state it sets.

```tsx
import LinkIcon from '@icon/system/regular/link.svg';
import ShareIcon from '@icon/share.svg';
```
