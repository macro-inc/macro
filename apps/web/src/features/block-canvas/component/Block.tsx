import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { t } from '@app/lib/i18n';
import { FileSidePanelSections, SidePanel } from '@components/app/side-panel';
import {
  blockDataSignalAs,
  useBlockAliasedName,
  useBlockId,
  useIsNestedBlock,
} from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMethodRegistration } from '@core/orchestrator';
import { blockFileSignal, blockHandleSignal } from '@core/signal/load';
import { useCanEdit } from '@core/signal/permissions';
import { useSearchParams } from '@solidjs/router';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import type { CanvasView } from '../core/view';
import type { CanvasData } from '../definition';
import { CanvasHeader } from '../views/canvas-header';
import { MobileCanvasHeader } from '../views/mobile/canvas-header';
import { CanvasDocument, type CanvasDocumentMethods } from './CanvasDocument';
import { useDecksOffered } from './use-decks-offered';

export type BlockCanvasProps = {
  view?: CanvasView;
};

export default function BlockCanvas(props: BlockCanvasProps) {
  useBlockEntityCommands();
  const documentId = useBlockId();
  const data = blockDataSignalAs<CanvasData>('canvas');
  const isNested = useIsNestedBlock();
  // The Slides block is a canvas opened as its deck.
  const deck = useBlockAliasedName() === 'slides';
  const decks = useDecksOffered();
  const canEdit = useCanEdit();
  const file = blockFileSignal.get;
  const blockHandle = blockHandleSignal.get;
  const [locationParams] = useSearchParams();

  const registerMethods = (methods: Partial<CanvasDocumentMethods>) => {
    createMethodRegistration(blockHandle, methods);
  };

  return (
    <DocumentBlockContainer
      loadingFallback={
        <Skeleton.EditorFrame
          label={t('common.loading')}
          canvas={<Skeleton.Box class="size-full" radius="lg" />}
        />
      }
    >
      <SidePanel.Root defaultOpen={false} floating>
        <CanvasDocument
          documentId={documentId}
          file={file()}
          shared={data()?.shared}
          canEdit={canEdit()}
          isNested={isNested}
          deck={deck}
          decks={decks()}
          view={props.view}
          locationParams={locationParams}
          registerMethods={registerMethods}
        >
          {(content, state) => {
            return (
              <div
                class="size-full select-none flex flex-col"
                onClick={(event) => {
                  if (isNested) event.stopPropagation();
                }}
              >
                <Show when={!isNested} fallback={content}>
                  <SidePanel.Layout floating>
                    <FileSidePanelSections />
                    <div class="flex size-full min-w-0 flex-col overflow-hidden">
                      <div>
                        <Show
                          when={isTouchDevice()}
                          fallback={<CanvasHeader state={state} />}
                        >
                          <MobileCanvasHeader state={state} />
                        </Show>
                      </div>
                      {content}
                    </div>
                  </SidePanel.Layout>
                </Show>
              </div>
            );
          }}
        </CanvasDocument>
      </SidePanel.Root>
    </DocumentBlockContainer>
  );
}
