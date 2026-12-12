import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import { Skeleton } from '@ui/components/Skeleton';
import { createEffect, Suspense } from 'solid-js';
import type { FolderDraft, FolderSubmission } from './core/folder-composer';
import { createFolderCommands } from './queries/folder-creation';
import { CreateFolder } from './views/create-folder';

type FolderComposeProps = {
  parentId?: string;
  destination?: string;
  source?: string;
  initialDraft?: FolderDraft;
};

async function settleFolderSubmission(
  submission: FolderSubmission,
  options: FolderComposeProps,
  layout: Pick<
    ReturnType<typeof useSplitLayout>,
    'popoverSplit' | 'openWithSplit'
  >
) {
  const outcome = await submission.result;
  if (outcome.type === 'failed') {
    toast.failure(t('entityActions.toastFolderCreateFailed'), {
      subtext: outcome.draft.error ?? t('common.pleaseTryAgain'),
      stack: true,
      actions: [
        {
          label: t('common.retry'),
          icon: ArrowCounterClockwise,
          onClick: () => {
            layout.popoverSplit({
              type: 'component',
              id: 'folder-compose',
              params: { ...options, initialDraft: outcome.draft },
            });
          },
        },
      ],
    });
    return;
  }
  toast.success(t('entityActions.toastFolderCreated', { name: outcome.name }), {
    titleIcon: FolderIcon,
    dismissStyle: 'icon',
    stack: true,
    actions: [
      {
        label: t('entityActions.open'),
        icon: ArrowSquareOutIcon,
        trailingIcon: true,
        onClick: () => {
          layout.openWithSplit({ type: 'project', id: outcome.id });
        },
      },
    ],
  });
}

export function FolderComposeView(props: FolderComposeProps) {
  const layout = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  const commands = createFolderCommands({
    parentId: props.parentId,
    source: props.source,
  });
  createEffect(() => panel.handle.setDisplayName(t('drive.newFolderInline')));
  const close = () => panel.handle.close();
  return (
    <SplitPanel.Root class="bg-transparent">
      <SplitPanel.Body>
        <Suspense fallback={<FolderComposerSkeleton />}>
          <CreateFolder
            commands={commands}
            showUploads={!isTouchDevice()}
            destination={
              props.destination ??
              (props.parentId
                ? t('drive.selectedFolder')
                : t('drive.driveRoot'))
            }
            initialDraft={props.initialDraft}
            onClose={close}
            onExpand={
              panel.handle.isPopover()
                ? (initialDraft) => {
                    layout.openWithSplit(
                      {
                        type: 'component',
                        id: 'folder-compose',
                        params: { ...props, initialDraft },
                      },
                      { preferNewSplit: true }
                    );
                    close();
                  }
                : undefined
            }
            onSubmit={(submission) => {
              const options = {
                parentId: props.parentId,
                destination: props.destination,
                source: props.source,
              };
              close();
              fireAndForget(
                settleFolderSubmission(submission, options, layout),
                'drive-view'
              );
            }}
          />
        </Suspense>
      </SplitPanel.Body>
    </SplitPanel.Root>
  );
}

/** The folder composer's header, name, tags, and drop area. */
function FolderComposerSkeleton() {
  return (
    <Skeleton.Root
      label={t('drive.loadingNewFolder')}
      class="flex h-full min-h-0 flex-col gap-4 p-4"
    >
      <Skeleton.Box radius="full" class="size-8 self-end" />
      <span class="flex flex-col gap-4 px-2">
        <Skeleton.Line size="lg" width="1/3" />
        <Skeleton.Box radius="full" class="h-6 w-20" />
      </span>
      <Skeleton.Box radius="lg" class="mx-2 min-h-60 flex-1" />
    </Skeleton.Root>
  );
}
