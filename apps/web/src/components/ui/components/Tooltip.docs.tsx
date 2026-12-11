import { defineDoc } from '@app/features/ui-gallery/types';
import { Tooltip, TruncatedCellText, TruncatedText } from './Tooltip';

// #region demo:truncated
function TruncatedDemo() {
  let title!: HTMLSpanElement;
  return (
    <Tooltip.Root measureTarget={() => title}>
      <Tooltip.Trigger class="max-w-40 truncate" as="button">
        <span ref={title} class="block truncate">
          A conversation title that does not fit in the available space
        </span>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>
          A conversation title that does not fit in the available space
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}
// #endregion

// #region demo:truncated-text
function TruncatedTextDemo() {
  return (
    <div class="flex max-w-40 flex-col gap-1">
      <TruncatedText text="Short name" />
      <TruncatedText text="A channel name that does not fit in the available space" />
    </div>
  );
}
// #endregion

// #region demo:truncated-cell-text
function TruncatedCellTextDemo() {
  return (
    <div class="flex max-w-40 flex-col gap-1">
      <TruncatedCellText text="Short field" />
      <TruncatedCellText text="A board card field name that does not fit in its column" />
    </div>
  );
}
// #endregion

export default defineDoc({
  name: 'Tooltip',
  category: 'Feedback',
  description:
    "Tooltips open on desktop hover or keyboard focus and add what the trigger does not show: an icon-only control's name, a shortcut, a reason. Both assembled tooltips and compound roots accept measureTarget to show content only while the measured element's text is out of sight (hidden, overflowing, or past its line clamp), checking again at each opening; TruncatedText does this for one line of text, and TruncatedCellText does it with a native title for cells repeated by the hundred.",
  exports: ['Tooltip', 'TruncatedText', 'TruncatedCellText'],
  import: "import { Tooltip, TruncatedCellText, TruncatedText } from '@ui';",
  demos: [
    {
      id: 'truncated',
      title: 'Truncated title',
      description:
        'Resize the viewport and focus the title to check its overflow.',
      render: TruncatedDemo,
    },
    {
      id: 'truncated-text',
      title: 'TruncatedText',
      description:
        'Only the name that is cut off shows a tooltip; the one that fits shows none.',
      render: TruncatedTextDemo,
    },
    {
      id: 'truncated-cell-text',
      title: 'TruncatedCellText',
      description:
        'Board cards and gantt rows: hover the cut-off name for its native title; no tooltip root is mounted per cell.',
      render: TruncatedCellTextDemo,
    },
  ],
});
