import { defineDoc } from '@app/features/ui-gallery/types';
import { For } from 'solid-js';
import { type TreeRailGeometry, TreeRails } from './TreeRails';

// #region demo:tree
// Each row's marker is a 1rem box, one 1.5rem step right of its parent's.
const GEOMETRY: TreeRailGeometry = {
  left: 'calc(0.5rem - var(--channel-rail-width) / 2)',
  step: '1.5rem',
  elbowWidth: '1rem',
  elbowHeight: '1rem',
  startTop: '1.5rem',
};

const ROWS = [
  { name: 'Plan the reading room', ancestorRails: [], startsRail: true },
  { name: 'Write the brief', ancestorRails: [true], startsRail: true },
  { name: 'Collect references', ancestorRails: [true, true] },
  { name: 'Review the draft', ancestorRails: [true, false] },
  { name: 'Order the shelves', ancestorRails: [false] },
];

function TreeDemo() {
  return (
    <ul class="w-72 text-sm">
      <For each={ROWS}>
        {(row) => (
          <li
            class="relative isolate flex h-8 items-center gap-2"
            style={{
              'padding-left': `calc(${row.ancestorRails.length} * ${GEOMETRY.step})`,
            }}
          >
            <TreeRails
              ancestorRails={row.ancestorRails}
              startsRail={row.startsRail}
              geometry={GEOMETRY}
            />
            <span class="grid size-4 place-items-center" aria-hidden="true">
              <span class="size-1.5 rounded-full bg-ink-muted" />
            </span>
            {row.name}
          </li>
        )}
      </For>
    </ul>
  );
}
// #endregion

export default defineDoc({
  name: 'TreeRails',
  category: 'Data Display',
  status: 'stable',
  description:
    'The thread lines between a row and the rows nested under it, as channel threads and the task tree draw them. Each row draws its own pieces: a rail for every ancestor with a later child, an elbow into the row, and the start of its own rail. RailLine and RailElbow are the two pieces, for a layout that places them itself.',
  exports: ['TreeRails', 'RailLine', 'RailElbow'],
  import: "import { TreeRails } from '@ui';",
  demos: [
    {
      id: 'tree',
      title: 'Three levels',
      description:
        'The first child keeps its parent rail running; the last child ends it.',
      render: TreeDemo,
    },
  ],
});
