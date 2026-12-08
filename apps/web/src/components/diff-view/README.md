# Diff view

File diffs from one unified patch, drawn with Pierre. `DiffView.Root` pairs the
host's `files` with the `patch`, and holds the diff style, collapse state, and
the file to scroll to (`active`). A list renderer draws the files:
`DiffView.Stack` gives each file its own card and Pierre instance.

Patch parsing runs through the shared render queue after the pane shell mounts.
Unchanged patch invalidations keep parsed entries and Pierre instances intact,
including when a host switches between split and full-width layouts.
`Stack` keeps lightweight file headers and defers expanded diff bodies until their
cards approach the scroll viewport. The render queue yields between file bodies;
selecting a file also schedules its body, even outside the viewport, and a
queued body whose card scrolls past before its turn is dropped. In a stack of
more than 50 files, a body that scrolls about two viewports away is released and
leaves a spacer at its measured height, so the page keeps its length; it shows a
skeleton at that height as it approaches and mounts again. Only vertical
distance releases: a hidden tab or a phone pager's side page keeps its bodies.
A body the person has pressed or focused (a selection, a reply being written)
and the file being jumped to stay mounted.
Diffs over 500 rows (`needsLineWindowing`) render through Pierre's
`Virtualizer` against the scroll owner, drawing only rows near the viewport;
shorter diffs stay plain, since the virtualizer re-measures every connected
file on each resize. A line reveal into a row not drawn yet scrolls to Pierre's
estimated offset (`PierreFileDiff`'s `ref` handle) and centres the row once it
renders. Long diffs highlight in a worker (`pierre/diff-workers.ts`), in the
stack and in `DiffExcerpt`, which windows a long hunk inside its own scroll box:
the rows paint as plain text, then repaint with the same tokens the main thread
would produce. The stack holds the pool while it has a long diff, and a long body
shows its skeleton until the pool is ready; a line jump into it waits for the
body. If the pool fails, or a worker cannot load and it does not start within
10 s, long diffs highlight on the main thread. The pool caches a few results by
diff object, so a released long body that returns paints highlighted at once.
Each excerpt hunk is cropped once per parsed file (`captured-diff-excerpt.ts`),
so comments on one hunk share a single highlight. Highlighting only the visible
lines would be wrong, since a grammar's state carries from one line to the next.
Selecting a file keeps its header aligned while queued diffs or asynchronous
highlighting change earlier card heights. Wheel, pointer, and keyboard interaction
release the anchor so manual scrolling and review-note editing remain unrestricted.
Refreshing files or patch text does not reselect an unchanged active file after
that release; an initial pending selection still waits for its file card.

`Root` keeps patch parsing separate from the stack's body-reveal queue.
`create-diff-reveal.ts` owns viewport observation, body release and
file-card registration; scroll anchoring stays in `Stack` and also reacts to
later highlighting. `Stack` times a jump to a file or line as the `diff.jump`
UI operation, and a windowed or worker-highlighted diff's render as
`diff.render`, with the worker's highlight as its `diff.highlight` child.
Both queues are scoped to their respective Solid owners. A host that animates
an exit retains those owners until the visual exit completes.
Annotation roots inherit the mounting Solid owner so deferred Pierre callbacks
retain provider context and clean up with the file. Each annotation key keeps
one root across Pierre re-renders, so a reply being written survives them.

Each file is an outlined `@ui` `Card` with a 40px sticky header: a ghost
disclosure button, the status letter and `text-xs` path (directory in
`text-ink-subtle`), and `text-xs` counts. Both default and custom headers use
an opaque `bg-surface` with `hover:overlay-hover`, so diff text never shows through
the sticky row on hover. By default, only the disclosure and path controls toggle
collapse. Hosts can opt into `collapseOnHeaderClick`; non-interactive header space
then toggles the file while buttons, links, form controls, and composite control
groups keep their own actions. Toolbar parts use standard `Button` and `Tabs`
sizes, and backgrounds come from the card's depth.
The disclosure caret keeps `aria-expanded` and rotates with the diff state, but
an expanded diff does not give its Button a selected fill. Open popup triggers
and genuine `aria-pressed` action toggles keep their separate active styling.

The host composes the rest:

- Each file's sticky header, from `DiffView.CollapseButton`, `DiffView.FilePath`,
  `DiffView.FileCounts`, and its own actions. The default header is the first three.
- Content under lines (`annotations`, `renderAnnotation`), and the gutter **+**
  for picking lines (`onSelectLines`). `selection` lights one range per file:
  the range being annotated, or one the host points at, such as a focused
  comment's. `reveal` names lines to scroll in once the `active` file has
  scrolled into place (a code link's); keep them in `selection` too, since the
  lit line is the one found. Omit these for a read-only diff.
- Toolbar parts, `DiffView.CollapseAll` and `DiffView.StyleToggle`, anywhere
  inside `Root`.
- Host-only stack layout through `contentClass`, `headerClass`, and per-card
  `fileClass`, plus optional Pierre `hunkSeparators`. PR cards opt into
  `fileOffset={2}` and `fileVariant="filled"` so Card and Layer own each rounded,
  borderless header/diff surface two depths above its host, including Pierre's
  renderer and nested annotations. Omit these props and the style props to
  retain shared agent-session defaults.
- File-level `footer` content when stored comments do not include a reliable diff
  side. Do not invent line anchors from incomplete comment metadata.
- Optional `renderNote` replaces missing-diff notes for host-owned states such as PR size-budget omissions. Return undefined to keep the existing shared note; loading, binary and agent-session defaults remain unchanged.
- Optional `scrollElement` uses a host page as the vertical scroll owner. Viewport
  gating, file/line anchoring, and user-input release bind to that element;
  `stickyOffset` accounts for host tabs/toolbars in headers and file jumps.
  Omit both props to retain the standalone agent-session scroller and offsets.
- Optional `StyleToggle.splitDisabled` keeps the Split choice visible but inactive
  when the host cannot fit side-by-side diffs; the default remains enabled.
- Collapse state that persists, by passing `collapse`; the default lives in memory.
  Files with at most 40 additions + deletions start expanded; larger files start
  collapsed. Individual toggles and Collapse all / Expand all override defaults.
- `DiffCounts` for compact numeric totals, or `DiffStats` for those same totals
  beside five green/red squares showing the addition/deletion proportion. A static
  diagonal hatch and inset edge give the squares texture without changing their size.
  Exact totals remain accessible without relying on color. Zero totals show neutral squares.

```tsx
<DiffView.Root files={files()} patch={patch()} diffStyle={style()} active={active()}>
  <DiffView.CollapseAll />
  <DiffView.Stack
    header={(entry) => (
      <>
        <DiffView.CollapseButton />
        <DiffView.FilePath />
        <CopyPathButton path={entry.file.path} />
      </>
    )}
  />
</DiffView.Root>
```

## Comments under lines

`createDiffComments` turns a host's items into the four annotation props above.
It hangs each item under the last line of its `LineRange` (grouping items that
end on the same line, like a GitHub thread), holds the one comment being
written, and lights the lines of the thread with focus. The host renders each
line's `CommentSpot`, its items and the draft when it is there; `CommentThread`
has the parts for GitHub-style threads (`Root`, `Comment`, `Reply`, and a
controlled `Composer`). Agent review notes render their own `NoteAnnotation`
through the same layer.

```tsx
const comments = createDiffComments({
  items: threads,
  rangeOf: (thread) => thread.range,
  render: (spot) => <ReviewThread spot={spot} comments={comments} />,
});
<DiffView.Stack
  annotations={comments.annotations}
  renderAnnotation={comments.renderAnnotation}
  selection={comments.selection}
  onSelectLines={comments.onSelectLines}
/>;
```

A `LineRange` ends on `side`. A unified range dragged from deleted lines into
added ones also has `startSide`, and each end is in its own side's numbering,
which is GitHub's `start_side` model.

Pierre decides where annotation rows go: under a line on one side, or above the
first hunk for line 0. Their content is ours and renders in the light DOM, where
it would inherit Pierre's mono font; the layer sets `font-sans`. The row itself
is drawn in Pierre's shadow root: `--diffs-annotation-min-height` can be set from
outside, but its background and padding need `unsafeCSS`, which targets Pierre's
markup and can break on an upgrade. Pierre re-creates an annotation's element
when rows before it change and on every Unified/Split switch, so the draft lives
in the layer or with the host (`draft` option), never in the rendered editor.

`pierre/theme.ts` holds the theme signal and CSS variables every Pierre diff in
the app shares, including the transcript's tool-call diffs. Examples, including
review threads and a generated changeset of up to 500 files, live at
`/debug/diff-view-ui` in local builds.

## Captured excerpts

`captured-diff-excerpt.ts` rebases a captured hunk into a standalone file diff. `DiffExcerpt.tsx` renders the bounded window with caller-provided labels and file action. Hosts retain their own anchor lookup and pass a matching excerpt. The excerpt declares `data-pager-swipe-ignore` so the shared Pager does not claim touches inside its interactive diff.
