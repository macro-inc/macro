import { useSplitLayout } from '@components/app/split-layout/layout';
import type { BlockName } from '@core/block';
import {
  fileTypeToBlockName,
  resolveBlockAlias,
} from '@core/constant/allBlocks';
import type { HomeWidget } from '@service-storage/home-widgets';

/** The block a widget's item opens in. */
export function widgetBlock(widget: HomeWidget): BlockName {
  if (widget.itemType === 'database') return 'database';
  return resolveBlockAlias(fileTypeToBlockName(widget.fileType));
}

/**
 * Open a widget's item: in the focused split, or a new one when asked (a
 * Shift-click). Create it where the view sets up.
 */
export function useOpenWidget() {
  const layout = useSplitLayout();
  return (widget: HomeWidget, options: { newSplit?: boolean } = {}) =>
    layout.openWithSplit(
      { type: widgetBlock(widget), id: widget.itemId },
      { preferNewSplit: options.newSplit, activate: true }
    );
}
