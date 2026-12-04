import { SplitFileMenu } from '@components/app/split-layout/components/SplitFileMenu';
import type { BlockAlias, BlockName } from '@core/block';
import {
  PREVIEW_UNAVAILABLE_OPS,
  usePreviewUnavailableHeader,
} from './preview-unavailable-parts';

/**
 * The menu of a file whose load failed or hasn't finished, for a header that
 * names it: the file's access comes from its queries, since no load brought it.
 */
export function UnavailableFileMenu(props: {
  documentId: string;
  entityKind: BlockName | BlockAlias;
  /** Where the view around it has no Share of its own. */
  withShare?: boolean;
  buttonClass?: string;
  onDelete?: () => void;
}) {
  const header = usePreviewUnavailableHeader(props);
  return (
    <SplitFileMenu
      id={props.documentId}
      itemType="document"
      name={header.name()}
      ops={PREVIEW_UNAVAILABLE_OPS}
      tools={props.withShare ? [header.share] : undefined}
      entityKind={props.entityKind}
      permissions={header.permissions()}
      onDelete={props.onDelete}
      buttonClass={props.buttonClass}
    />
  );
}
