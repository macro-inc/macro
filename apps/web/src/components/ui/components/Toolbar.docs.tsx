import { defineDoc } from '@app/features/ui-gallery/types';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import ZoomOutIcon from '@icon/system/regular/magnifying-glass-minus.svg';
import ZoomInIcon from '@icon/system/regular/magnifying-glass-plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { createSignal } from 'solid-js';
import { Input } from './Input';
import { Toolbar } from './Toolbar';

// #region demo:basic
function BasicDemo() {
  return (
    <Toolbar size="icon-sm">
      <Toolbar.Group>
        <Toolbar.Button aria-label="Undo" tooltip="Undo">
          <ArrowCounterClockwiseIcon class="size-4" />
        </Toolbar.Button>
      </Toolbar.Group>
      <Toolbar.Divider />
      <Toolbar.Group>
        <Toolbar.Button aria-label="Copy" tooltip="Copy">
          <CopyIcon class="size-4" />
        </Toolbar.Button>
        <Toolbar.Button aria-label="Copy link" tooltip="Copy link">
          <LinkIcon class="size-4" />
        </Toolbar.Button>
      </Toolbar.Group>
      <Toolbar.Divider />
      <Toolbar.Button
        aria-label="Delete"
        tooltip="Delete"
        class="text-failure-ink"
      >
        <TrashIcon class="size-4" />
      </Toolbar.Button>
    </Toolbar>
  );
}
// #endregion

// #region demo:medium
function MediumDemo() {
  const [zoom, setZoom] = createSignal(100);

  return (
    <Toolbar size="md">
      <Toolbar.Button onClick={() => setZoom(100)}>
        Fit to screen
      </Toolbar.Button>
      <Toolbar.Divider />
      <Toolbar.Group>
        <Toolbar.Button
          aria-label="Zoom out"
          tooltip="Zoom out"
          size="icon-md"
          onClick={() => setZoom((value) => Math.max(25, value - 25))}
        >
          <ZoomOutIcon class="size-4" />
        </Toolbar.Button>
        <Toolbar.Button class="w-14 tabular-nums" onClick={() => setZoom(100)}>
          {zoom()}%
        </Toolbar.Button>
        <Toolbar.Button
          aria-label="Zoom in"
          tooltip="Zoom in"
          size="icon-md"
          onClick={() => setZoom((value) => Math.min(200, value + 25))}
        >
          <ZoomInIcon class="size-4" />
        </Toolbar.Button>
      </Toolbar.Group>
    </Toolbar>
  );
}
// #endregion

// #region demo:input
function InputDemo() {
  return (
    <Toolbar size="sm">
      <Input size="toolbar" aria-label="Name" placeholder="Name" class="w-48" />
      <Toolbar.Button>Cancel</Toolbar.Button>
      <Toolbar.Button variant="primary">Save</Toolbar.Button>
    </Toolbar>
  );
}
// #endregion

export default defineDoc({
  name: 'Toolbar',
  category: 'Actions',
  description:
    'A floating surface for compact actions. It owns the frame and gives contained buttons small corners, with shared size and variant defaults.',
  status: 'stable',
  exports: ['Toolbar'],
  import: "import { Toolbar } from '@ui';",
  demos: [
    {
      id: 'basic',
      title: 'Basic',
      description:
        'Group related buttons and separate distinct action sets with `Toolbar.Divider`.',
      render: BasicDemo,
    },
    {
      id: 'medium',
      title: 'Medium with text',
      description:
        'The `md` size supports text actions and compact widgets alongside icon controls.',
      render: MediumDemo,
    },
    {
      id: 'input',
      title: 'Inline edit',
      description:
        'An `Input` with `size="toolbar"` has the height and text size of `sm` buttons, so an inline edit (field, Cancel, Save) can replace a small toolbar\'s actions in place.',
      render: InputDemo,
    },
  ],
});
