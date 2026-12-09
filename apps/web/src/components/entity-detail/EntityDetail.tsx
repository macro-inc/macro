import {
  FileDetailUnavailableHeader,
  useFileDetailUnavailableHeader,
} from '@app/features/drive-view/components/FileDetail';
import {
  CanvasDetail,
  type CanvasDetailContext,
} from '@app/features/drive-view/views/CanvasDetail';
import {
  CodeDetail,
  type CodeDetailContext,
} from '@app/features/drive-view/views/CodeDetail';
import {
  ImageDetail,
  type ImageDetailContext,
} from '@app/features/drive-view/views/ImageDetail';
import {
  MarkdownDetail,
  type MarkdownDetailContext,
} from '@app/features/drive-view/views/MarkdownDetail';
import type { PdfDetailContext } from '@app/features/drive-view/views/PdfDetail';
import {
  UnknownDetail,
  type UnknownDetailContext,
} from '@app/features/drive-view/views/UnknownDetail';
import {
  VideoDetail,
  type VideoDetailContext,
} from '@app/features/drive-view/views/VideoDetail';
import { getChannelEntityTarget } from '@app/features/next-soup/utils';
import type { ProjectEntityDetailOptions } from '@app/features/projects/project-entity-detail';
import { t } from '@app/lib/i18n';
import { TraceFlow } from '@app/observability/flow';
import type { MarkdownDocumentKind } from '@block-md/types';
import {
  ChannelDetail,
  type ChannelDetailContext,
  type ChannelDetailProps,
  ChannelDetailTopBar,
} from '@channel/Channel/ChannelDetail';
import type { ChannelTargetRequest } from '@channel/Channel/ChannelSurface';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { PreviewFrame, PreviewPanel } from '@components/app/PreviewPanel';
import { previewBlockTarget } from '@components/app/previewTarget';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import type { BlockAlias, BlockName } from '@core/block';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { lazyNamed } from '@core/util/lazyNamed';
import { Skeleton } from '@ui/components/Skeleton';
import {
  children,
  createMemo,
  type JSX,
  Match,
  Show,
  Suspense,
  Switch,
  untrack,
} from 'solid-js';
import type { EntityDetailTarget } from './entity-detail-target';
import { FileSplitHeader, UnloadedFileSplitHeader } from './FileSplitHeader';

// The project detail loads with the first project opened.
const ProjectEntityDetail = lazyNamed(
  () => import('@app/features/projects/project-entity-detail'),
  'ProjectEntityDetail'
);

// PDF.js and its viewer are only needed once a PDF is opened.
const PdfDetail = lazyNamed(
  () => import('@app/features/drive-view/views/PdfDetail'),
  'PdfDetail'
);

type DocumentDetailContext =
  | MarkdownDetailContext
  | CodeDetailContext
  | CanvasDetailContext
  | ImageDetailContext
  | VideoDetailContext
  | PdfDetailContext
  | UnknownDetailContext;

export type EntityDetailContext =
  | ({ type: 'document' } & DocumentDetailContext)
  | ({ type: 'channel' } & ChannelDetailContext);

export type EntityDetailProps = {
  target: EntityDetailTarget;
  previewHeaderLeading?: JSX.Element;
  navigationRequest?: number | string;
  /** Composer focus and Esc for a conversation; see {@link ChannelDetailProps}. */
  channel?: Pick<
    ChannelDetailProps,
    'autofocus' | 'composerFocusRequest' | 'onEscapeToList'
  >;
  /** A task project's section and actions, which the host keeps. */
  initiative?: ProjectEntityDetailOptions;
  /** The hosted file menu's Delete and Duplicate. */
  onClose?: () => void;
  onDuplicate?: (id: string, name: string) => void;
  children?: (context: EntityDetailContext) => JSX.Element;
};

function ResolvedEntityDetailChildren(props: {
  render?: EntityDetailProps['children'];
  context: EntityDetailContext;
  fallback?: JSX.Element;
}) {
  const resolved = children(() => {
    if (props.render) return props.render(props.context);
    return props.fallback;
  });
  return <>{resolved()}</>;
}

function PreviewPanelEntityDetail(props: EntityDetailProps) {
  const orchestrator = useGlobalBlockOrchestrator();
  const panel = useSplitPanelOrThrow();

  return (
    <PreviewPanel
      target={previewBlockTarget(props.target)}
      orchestrator={orchestrator}
      splitPanelContext={panel}
      headerLeading={props.previewHeaderLeading}
    />
  );
}

/**
 * A task project in its inline frame: the project draws its own header, and
 * the host keeps focus until the project is used. Each project's load is an
 * `entity.detail` flow. The host provides the `ViewBreadcrumbs` the project's
 * crumb joins; without `initiative` options, the project's section tabs and
 * Delete navigate as they do in Tasks.
 */
function InitiativeEntityDetail(props: {
  projectId: string;
  navigationRequest?: number | string;
  options?: ProjectEntityDetailOptions;
}) {
  const panel = useSplitPanelOrThrow();
  const section = () => props.options?.section ?? 'overview';
  return (
    <div class="flex size-full min-h-0">
      <PreviewFrame
        splitPanelContext={panel}
        hideHeader
        locationKey={() =>
          `${props.projectId}:${section()}:${props.options?.discussionId}:${props.navigationRequest}`
        }
      >
        <TraceFlow
          name="entity.detail"
          key={() => props.projectId}
          attributes={{
            'entity.type': 'initiative',
            'entity.id': props.projectId,
          }}
        >
          <Suspense fallback={<Skeleton.DocPage label={t('common.loading')} />}>
            <ProjectEntityDetail
              projectId={props.projectId}
              navigationRequest={props.navigationRequest}
              section={section()}
              discussionId={props.options?.discussionId}
              breadcrumbOrder={props.options?.breadcrumbOrder ?? 0}
              onSectionChange={props.options?.onSectionChange}
              onDelete={props.options?.onDelete}
            />
          </Suspense>
        </TraceFlow>
      </PreviewFrame>
    </div>
  );
}

function markdownKind(kind: BlockName | BlockAlias): MarkdownDocumentKind {
  if (kind === 'task' || kind === 'snippet' || kind === 'skill') return kind;
  return 'document';
}

export function entityDetailBlockType(
  target: EntityDetailTarget
): BlockName | BlockAlias | undefined {
  if (target.type !== 'document') return;

  const subType = target.subType?.type;
  const blockType = fileTypeToBlockName(
    subType === 'task' || subType === 'snippet' || subType === 'skill'
      ? subType
      : target.fileType
  );
  if (
    blockType === 'md' ||
    blockType === 'task' ||
    blockType === 'snippet' ||
    blockType === 'skill' ||
    blockType === 'canvas' ||
    blockType === 'spreadsheet' ||
    blockType === 'code' ||
    blockType === 'csv' ||
    blockType === 'image' ||
    blockType === 'pdf' ||
    blockType === 'video' ||
    blockType === 'unknown'
  ) {
    return blockType;
  }
}

/** Whether the target's detail is {@link MarkdownDetail}; files have their own. */
export function entityDetailOpensMarkdown(target: EntityDetailTarget) {
  const blockType = entityDetailBlockType(target);
  return (
    blockType === 'md' ||
    blockType === 'task' ||
    blockType === 'snippet' ||
    blockType === 'skill'
  );
}

/**
 * Whether the target's detail contributes a split header, so a touch host
 * shows it in a `SplitHeaderScope` like the standalone view does. Add a type
 * here once its detail renders its standalone header.
 */
export function entityDetailHostsSplitHeader(target: EntityDetailTarget) {
  const blockType = entityDetailBlockType(target);
  if (!blockType) return false;
  return (
    entityDetailOpensMarkdown(target) ||
    FILE_DETAIL_BLOCK_TYPES.includes(blockType)
  );
}

/** File details that render {@link FileSplitHeader} in a hosted header. */
const FILE_DETAIL_BLOCK_TYPES: readonly (BlockName | BlockAlias)[] = [
  'code',
  'csv',
  'canvas',
  'image',
  'video',
  'pdf',
  'unknown',
];

type ChannelDetailTarget = {
  channelId: string;
  target: ChannelTargetRequest | undefined;
  fallbackName?: string;
};

function channelDetailTarget(
  target: EntityDetailTarget
): ChannelDetailTarget | undefined {
  if (
    target.type !== 'channel' &&
    target.type !== 'channel_message' &&
    target.type !== 'channel_thread'
  ) {
    return undefined;
  }
  const clickTarget = getChannelEntityTarget(target);
  return {
    channelId: target.type === 'channel' ? target.id : target.channelId,
    target:
      clickTarget?.kind === 'message'
        ? {
            kind: 'message',
            messageId: clickTarget.messageId,
            threadId: clickTarget.threadId,
          }
        : clickTarget,
    fallbackName: target.fallbackName,
  };
}

export function EntityDetail(props: EntityDetailProps) {
  const documentTarget = () =>
    props.target.type === 'document' ? props.target : undefined;
  const blockType = () => entityDetailBlockType(props.target);
  const fileBlockType = () => {
    const type = blockType();
    return type && FILE_DETAIL_BLOCK_TYPES.includes(type) ? type : undefined;
  };
  // Resolved once per entry (untracked): a channel row's aim must not shift
  // and re-scroll when its notifications reconcile to read — PreviewPanel
  // applied the same rule by keying navigation on the explicit target only.
  const channelTarget = createMemo(() => {
    const target = props.target;
    return untrack(() => channelDetailTarget(target));
  });
  // A host showing hosted split headers gets each file's standalone header;
  // Markdown documents render theirs inside MarkdownDetail.
  const hostedHeader = useSplitHeaderScope();
  // A file that can't be shown has no load to bring that header: it names
  // itself beside its panel, after whatever the enclosing host shows there.
  const hostUnavailableHeader = useFileDetailUnavailableHeader();
  const unavailableHeader = () => (
    <>
      {hostUnavailableHeader?.()}
      <Show when={hostedHeader && fileBlockType()}>
        {(blockType) => (
          <UnloadedFileSplitHeader
            blockType={blockType()}
            documentId={props.target.id}
            fileType={documentTarget()?.fileType}
            fallbackName={documentTarget()?.fallbackName}
            onClose={props.onClose}
          />
        )}
      </Show>
    </>
  );
  const renderChildren = (context: DocumentDetailContext) => (
    <>
      <ResolvedEntityDetailChildren
        render={props.children}
        context={{ type: 'document', ...context }}
      />
      <Show when={hostedHeader && fileBlockType()}>
        {(blockType) => (
          <FileSplitHeader
            blockType={blockType()}
            documentMetadata={context.documentMetadata}
            userAccessLevel={context.userAccessLevel}
            fallbackName={documentTarget()?.fallbackName}
            operations={context.operations}
            download={context.download}
            onClose={props.onClose}
            onDuplicate={props.onDuplicate}
          />
        )}
      </Show>
    </>
  );

  return (
    <FileDetailUnavailableHeader value={unavailableHeader}>
      <Switch>
        <Match
          when={
            entityDetailOpensMarkdown(props.target)
              ? documentTarget()
              : undefined
          }
        >
          {(target) => (
            <MarkdownDetail
              documentId={target().id}
              kind={markdownKind(blockType()!)}
              fallbackName={target().fallbackName}
            >
              {(context) => <>{renderChildren(context)}</>}
            </MarkdownDetail>
          )}
        </Match>
        <Match when={blockType() === 'code' || blockType() === 'csv'}>
          <CodeDetail documentId={props.target.id}>
            {(context) => <>{renderChildren(context)}</>}
          </CodeDetail>
        </Match>
        <Match when={blockType() === 'canvas'}>
          <CanvasDetail documentId={props.target.id}>
            {(context) => <>{renderChildren(context)}</>}
          </CanvasDetail>
        </Match>
        <Match when={blockType() === 'image'}>
          <ImageDetail documentId={props.target.id}>
            {(context) => <>{renderChildren(context)}</>}
          </ImageDetail>
        </Match>
        <Match when={blockType() === 'video'}>
          <VideoDetail documentId={props.target.id}>
            {(context) => <>{renderChildren(context)}</>}
          </VideoDetail>
        </Match>
        <Match when={blockType() === 'pdf'}>
          <Suspense
            fallback={
              <Skeleton.DocPage label={t('common.loading')} variant="pdf" />
            }
          >
            <PdfDetail documentId={props.target.id}>
              {(context) => <>{renderChildren(context)}</>}
            </PdfDetail>
          </Suspense>
        </Match>
        <Match when={blockType() === 'unknown'}>
          <UnknownDetail documentId={props.target.id}>
            {(context) => <>{renderChildren(context)}</>}
          </UnknownDetail>
        </Match>
        <Match when={props.target.type === 'initiative' && props.target}>
          {(target) => (
            <InitiativeEntityDetail
              projectId={target().id}
              navigationRequest={props.navigationRequest}
              options={props.initiative}
            />
          )}
        </Match>
        <Match when={channelTarget()}>
          {(channel) => (
            <ChannelDetail
              channelId={channel().channelId}
              target={channel().target}
              navigationRequest={props.navigationRequest}
              fallbackName={channel().fallbackName}
              autofocus={props.channel?.autofocus}
              composerFocusRequest={props.channel?.composerFocusRequest}
              onEscapeToList={props.channel?.onEscapeToList}
            >
              {(context) => (
                <ResolvedEntityDetailChildren
                  render={props.children}
                  context={{ type: 'channel', ...context }}
                  fallback={
                    <ChannelDetailTopBar
                      channelId={context.channelId}
                      fallbackName={channel().fallbackName}
                    />
                  }
                />
              )}
            </ChannelDetail>
          )}
        </Match>
        <Match when={true}>
          <PreviewPanelEntityDetail
            target={props.target}
            previewHeaderLeading={props.previewHeaderLeading}
          />
        </Match>
      </Switch>
    </FileDetailUnavailableHeader>
  );
}
