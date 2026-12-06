import { type BlockAlias, type BlockName, useIsNestedBlock } from '@core/block';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazyNamed } from '@core/util/lazyNamed';
import { children, type ParentProps, Show, Suspense } from 'solid-js';

const MobilePreviewUnavailable = lazyNamed(
  () => import('./views/mobile/preview-unavailable'),
  'MobilePreviewUnavailable'
);
const DesktopPreviewUnavailableHeader = lazyNamed(
  () => import('./views/preview-unavailable-header'),
  'DesktopPreviewUnavailableHeader'
);

/**
 * A file that can't be shown, yet or at all, around the panel that says why,
 * with the file's name and its menu in place of its block's own header: the
 * phone header on touch, the split's title on desktop. A file nested in
 * another block (a card in a document) shows the panel alone: the split's
 * header belongs to the block around it.
 */
export function PreviewUnavailable(
  props: ParentProps<{
    documentId: string;
    entityKind: BlockName | BlockAlias;
  }>
) {
  const panel = children(() => props.children);
  const nested = useIsNestedBlock();
  return (
    <Show when={!nested} fallback={panel()}>
      <Show
        when={isTouchDevice()}
        fallback={
          <>
            <Suspense fallback={null}>
              <DesktopPreviewUnavailableHeader
                documentId={props.documentId}
                entityKind={props.entityKind}
              />
            </Suspense>
            {panel()}
          </>
        }
      >
        <Suspense fallback={null}>
          <MobilePreviewUnavailable
            documentId={props.documentId}
            entityKind={props.entityKind}
          >
            {panel()}
          </MobilePreviewUnavailable>
        </Suspense>
      </Show>
    </Show>
  );
}
