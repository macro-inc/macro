import type { BlockAlias, BlockName } from '@core/block';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazyNamed } from '@core/util/lazyNamed';
import { children, type ParentProps, Show, Suspense } from 'solid-js';

const MobilePreviewUnavailable = lazyNamed(
  () => import('./views/mobile/preview-unavailable'),
  'MobilePreviewUnavailable'
);

/**
 * A file that can't be shown, yet or at all, around the panel that says why.
 * Touch adds the phone header with the file's name and its menu; desktop
 * keeps the split's own header.
 */
export function PreviewUnavailable(
  props: ParentProps<{
    documentId: string;
    entityKind: BlockName | BlockAlias;
  }>
) {
  const panel = children(() => props.children);
  return (
    <Show when={isTouchDevice()} fallback={panel()}>
      <Suspense>
        <MobilePreviewUnavailable
          documentId={props.documentId}
          entityKind={props.entityKind}
        >
          {panel()}
        </MobilePreviewUnavailable>
      </Suspense>
    </Show>
  );
}
