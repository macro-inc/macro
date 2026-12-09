import { defineDoc } from '@app/features/ui-gallery/types';
import { For } from 'solid-js';
import { Skeleton } from './Skeleton';

// #region demo:atoms
function AtomsDemo() {
  return (
    <Skeleton.Root label="Loading profile" class="w-80">
      <div class="flex items-center gap-3">
        <Skeleton.Circle size={10} />
        <div class="flex min-w-0 flex-1 flex-col">
          <Skeleton.Line size="base" width="1/2" />
          <Skeleton.Line size="xs" width="1/3" />
        </div>
      </div>
      <Skeleton.Text lines={3} class="mt-3" />
      <Skeleton.Box aspect="16/9" radius="lg" class="mt-3 w-full" />
    </Skeleton.Root>
  );
}
// #endregion

// #region demo:lists
function ListsDemo() {
  return (
    <div class="grid w-full grid-cols-2 gap-6">
      <Skeleton.List label="Loading channels" variant="nav" count={5} />
      <Skeleton.List label="Loading files" variant="entity" count={4} />
      <Skeleton.List label="Loading messages" variant="message" count={3} />
      <Skeleton.List
        label="Loading channel messages"
        variant="channel-message"
        count={3}
        class="macro-message-width"
      />
      <Skeleton.List label="Loading threads" variant="thread" count={3} />
    </div>
  );
}
// #endregion

// #region demo:pane
function PaneDemo() {
  return (
    <div class="h-72 w-full">
      <Skeleton.Pane label="Loading view" />
    </div>
  );
}
// #endregion

// #region demo:table
function TableDemo() {
  return (
    <div class="flex w-full flex-col gap-6">
      <Skeleton.Table label="Loading table" rows={5} />
      <Skeleton.Table
        label="Loading sheet"
        variant="sheet"
        rows={6}
        columns={6}
      />
    </div>
  );
}
// #endregion

// #region demo:board
function BoardDemo() {
  return <Skeleton.Board label="Loading board" class="w-full" />;
}
// #endregion

// #region demo:doc-page
function DocPageDemo() {
  return (
    <div class="h-96 w-full">
      <Skeleton.DocPage label="Loading document" />
    </div>
  );
}
// #endregion

// #region demo:editor-frame
function EditorFrameDemo() {
  return (
    <div class="h-96 w-full">
      <Skeleton.Root label="Opening presentation" class="size-full">
        <Skeleton.EditorFrame
          top={<Skeleton.Box radius="sm" class="h-10 w-full" />}
          left={
            <For each={Array.from({ length: 4 })}>
              {() => <Skeleton.Box aspect="16/9" radius="sm" class="w-32" />}
            </For>
          }
          canvas={
            <Skeleton.Box
              aspect="16/9"
              radius="md"
              class="w-[min(80%,960px)]"
            />
          }
          bottom={<Skeleton.Line size="xs" width="1/4" />}
        />
      </Skeleton.Root>
    </div>
  );
}
// #endregion

// #region demo:inline
function InlineDemo() {
  return (
    <div class="flex w-80 flex-col gap-4">
      <p class="text-sm">
        Assigned to <Skeleton.Chip label="Loading mention" /> for review.
      </p>
      <Skeleton.Breadcrumb label="Loading location" />
      <Skeleton.Section label="Loading details" count={3} />
      <Skeleton.Media label="Loading image" aspect="16/9" />
    </div>
  );
}
// #endregion

// #region demo:calendar
function CalendarDemo() {
  return (
    <div class="h-96 w-full">
      <Skeleton.CalendarGrid label="Loading calendar" dayCount={5} />
    </div>
  );
}
// #endregion

export default defineDoc({
  name: 'Skeleton',
  category: 'Feedback',
  description:
    'Content loading placeholders composed to the loaded layout: one live region, five atoms, and presets for common shapes. Hidden for 150 ms, then fades in; static under reduced motion.',
  import: "import { Skeleton } from '@ui';",
  exports: ['Skeleton'],
  propTypes: [
    'SkeletonRootProps',
    'SkeletonLineProps',
    'SkeletonBoxProps',
    'SkeletonListProps',
    'SkeletonTableProps',
  ],
  wide: true,
  demos: [
    { id: 'atoms', title: 'Atoms', render: AtomsDemo },
    { id: 'lists', title: 'Rows and lists', render: ListsDemo, fill: true },
    { id: 'pane', title: 'Pane', render: PaneDemo, fill: true },
    { id: 'table', title: 'Table and sheet', render: TableDemo, fill: true },
    { id: 'board', title: 'Board', render: BoardDemo, fill: true },
    { id: 'doc-page', title: 'Document page', render: DocPageDemo, fill: true },
    {
      id: 'editor-frame',
      title: 'Editor frame',
      render: EditorFrameDemo,
      fill: true,
    },
    {
      id: 'inline',
      title: 'Chip, breadcrumb, section, media',
      render: InlineDemo,
    },
    {
      id: 'calendar',
      title: 'Calendar grid',
      render: CalendarDemo,
      fill: true,
    },
  ],
  guidelines: {
    do: [
      'Compose the skeleton to the loaded layout so nothing moves when content lands.',
      'Label every standalone skeleton with what is loading.',
      'Use `fallback={null}` only for invisible backstops.',
    ],
    dont: [
      'Use spinners, "Loading…" text, dots, pulses, or custom fills for content.',
      'Re-skeleton an area an outer boundary already drew.',
      'Put atoms outside a Skeleton.Root.',
    ],
  },
});
