import { MobileBlockHeader } from '@components/app/mobile-header/mobile-block-header';
import type { BlockAlias, BlockName } from '@core/block';
import type { ParentProps } from 'solid-js';
import {
  PREVIEW_UNAVAILABLE_OPS,
  usePreviewUnavailableHeader,
} from '../shared/preview-unavailable-parts';

/**
 * A file that can't be shown on touch, yet or at all: the phone header with
 * the file's name and its menu, over the panel that says why.
 */
export function MobilePreviewUnavailable(
  props: ParentProps<{
    documentId: string;
    entityKind: BlockName | BlockAlias;
  }>
) {
  const header = usePreviewUnavailableHeader(props);

  return (
    <>
      <MobileBlockHeader
        id={props.documentId}
        name={header.name()}
        entityKind={props.entityKind}
        permissions={header.permissions()}
        iconType={header.document()?.fileType ?? 'unknown'}
        menuTools={[header.share]}
        ops={PREVIEW_UNAVAILABLE_OPS}
      />
      {props.children}
    </>
  );
}
