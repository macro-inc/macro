/**
 * The video block: app chrome (header, file details) around the video
 * review. The one file that reads block state, once, for the feature below.
 */

import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { t } from '@app/lib/i18n';
import { FileSidePanelSections, SidePanel } from '@components/app/side-panel';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useCanComment, useIsDocumentOwner } from '@core/signal/permissions';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { MacroVideoReview } from './macro-video-review';
import { blockData } from './signal/blockData';
import { MobileVideoHeader } from './views/mobile/video-header';
import { VideoHeader } from './views/video-header';

export default function BlockVideo() {
  useBlockEntityCommands();
  const documentId = useBlockId();
  const canComment = useCanComment();
  const isOwner = useIsDocumentOwner();

  return (
    <DocumentBlockContainer
      loadingFallback={
        <Skeleton.Media
          label={t('common.loading')}
          aspect="16/9"
          class="mx-auto max-w-3xl p-6"
        />
      }
    >
      <div class="relative flex size-full flex-col overflow-hidden overscroll-none">
        <SidePanel.Layout defaultOpen={false} floating>
          <FileSidePanelSections />
          <div class="flex size-full min-w-0 flex-col overflow-hidden">
            <div class="relative">
              <Show when={isTouchDevice()} fallback={<VideoHeader />}>
                <MobileVideoHeader />
              </Show>
            </div>
            <div class="relative min-h-0 w-full grow overflow-hidden">
              <MacroVideoReview
                documentId={documentId}
                videoUrl={blockData()?.videoUrl}
                fileType={blockData()?.documentMetadata.fileType}
                canComment={canComment()}
                canModerate={isOwner()}
              />
            </div>
          </div>
        </SidePanel.Layout>
      </div>
    </DocumentBlockContainer>
  );
}
