import {
  fitEmbedHeight,
  isResizedByHand,
} from '@app/features/block-artifact/core/embed-height';
import {
  decodeEmbedSettings,
  type EmbedSettings,
} from '@app/features/block-artifact/core/embed-settings';
import { $updateArtifactEmbed } from '@app/features/block-artifact/embed-in-markdown';
import { ArtifactEmbedMenuItems } from '@app/features/block-artifact/views/artifact-embed-menu';
import { pollBodyHeight } from '@app/features/block-form/core/poll-card-layout';
import { openChatWithAgent } from '@app/features/chat/ChatWithAgentButton';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { globalSplitManager } from '@app/signal/splitLayout';
import { URL_PARAMS as CHANNEL_PARAMS } from '@block-channel/constants';
import { isInBlock, type PreviewState, useMaybeBlockName } from '@core/block';
import { EntityIcon } from '@core/component/EntityIcon';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { toast } from '@core/component/Toast/Toast';
import { resolveBlockAlias, verifyBlockName } from '@core/constant/allBlocks';
import {
  ENABLE_BLOCK_IN_BLOCK,
  enableArtifacts,
} from '@core/constant/featureFlags';
import { canNestBlock, createBlockInstance } from '@core/orchestrator';
import { blockElementSignal } from '@core/signal/blockElement';
import { getDisplayName, tryMacroId } from '@core/user';
import { copyBranchNameToClipboard } from '@core/util/branchName';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { matches } from '@core/util/match';
import Minimize from '@icon/system/regular/arrows-in.svg';
import SplitIcon from '@icon/system/regular/columns.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import GitBranchIcon from '@icon/system/regular/git-branch.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import Sparkle from '@icon/system/regular/sparkle.svg';
import LoadingSpinner from '@icon/system/regular/spinner.svg';
import TrashSimple from '@icon/system/regular/trash-simple.svg';
import {
  $convertCardToMention,
  $getId,
  $isDocumentCardNode,
  DEFAULT_PREVIEW_BOX,
  type DocumentCardDecoratorProps,
  HISTORY_MERGE_TAG,
  type PreviewBox,
  setDocumentCardPreviewComponent,
  unsetDocumentCardPreviewCache,
} from '@macro-inc/lexical-core';
import {
  type AccessiblePreviewItem,
  isAccessiblePreviewItem,
  isPreviewItemNoAccess,
} from '@queries/preview';
import { blockNameToItemType } from '@service-storage/client';
import { createCallback } from '@solid-primitives/rootless';
import { debounce } from '@solid-primitives/scheduled';
import { Button, Card, cn, Dropdown, Item } from '@ui';
import {
  $addUpdateTag,
  $createNodeSelection,
  $getNodeByKey,
  $setSelection,
} from 'lexical';
import type { JSX } from 'solid-js';
import {
  createEffect,
  createMemo,
  createRoot,
  createSignal,
  getOwner,
  Match,
  onCleanup,
  runWithOwner,
  Show,
  Suspense,
  Switch,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { formatDate } from '../../../../util/date';
import {
  TaskPropertiesPreview,
  TaskPropertiesPreviewProvider,
} from '../../../TaskPropertiesPreview';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { useMarkdownHost } from '../../context/MarkdownHostContext';
import { floatWithElement } from '../../directive/floatWithElement';
import { UPDATE_DOCUMENT_NAME_COMMAND } from '../../plugins';
import { removeNodeAndRestoreSelection } from '../../plugins/shared/removeNodeAndRestoreSelection';
import { dispatchInternalLayoutShift } from '../../plugins/shared/utils';
import { BlockLink, openDocument } from '../core/BlockLink';
import { DatabaseCard } from './DatabaseCard';

false && floatWithElement;

const ChannelMessageThreadCard = lazyNamed(
  () => import('./ChannelMessageThreadCard'),
  'ChannelMessageThreadCard'
);

const stringifyPreviewBox = ([width, height]: PreviewBox): [string, string] => {
  const widthStr = typeof width === 'string' ? width : `${width}px`;
  const heightStr = typeof height === 'string' ? height : `${height}px`;
  return [widthStr, heightStr];
};

/**
 * A card's header row: icon, title and description, actions. The loading
 * poll card draws the same row, so its question wraps as the loaded one does.
 */
function CardHeaderRow(props: {
  icon: JSX.Element;
  title: JSX.Element;
  description?: JSX.Element;
  actions: JSX.Element;
}) {
  return (
    <Card.Header class="shrink-0 py-2.5">
      <Item class="grid grid-cols-[1rem_minmax(0,1fr)_auto] items-start gap-x-2 border-0 p-0">
        <Item.Icon class="col-start-1 row-start-1">{props.icon}</Item.Icon>
        <Item.Content class="col-start-2 row-start-1">
          <Item.Title>{props.title}</Item.Title>
          <Show when={props.description}>
            {(description) => (
              <Item.Description class="text-left wrap-anywhere">
                {description()}
              </Item.Description>
            )}
          </Show>
        </Item.Content>
        <Item.Actions class="col-start-3 row-start-1 h-5">
          {props.actions}
        </Item.Actions>
      </Item>
    </Card.Header>
  );
}

const CardActionsIcon = () => (
  <DotsThree class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
);

/**
 * A poll card before its preview loads: the question (the card's name) in
 * the header, a line for its owner, and the body's reserved height.
 */
function PollCardPlaceholder(props: { name: string; bodyHeight: string }) {
  return (
    <>
      <CardHeaderRow
        icon={<EntityIcon targetType="form" size="xs" />}
        title={<span class="wrap-anywhere">{props.name}</span>}
        description={'\u00a0'}
        actions={
          <Button
            size="icon-sm"
            variant="ghost"
            disabled
            aria-label="Document card actions"
          >
            <CardActionsIcon />
          </Button>
        }
      />
      <Card.Body class="mx-3 mt-2 mb-3 p-0">
        <Card
          variant="filled"
          offset={1}
          role="status"
          class="w-full items-center justify-center overflow-hidden rounded-lg text-sm text-ink-muted"
          style={{ 'min-height': props.bodyHeight }}
        >
          Loading poll…
        </Card>
      </Card.Body>
    </>
  );
}

export function DocumentCard(props: DocumentCardDecoratorProps) {
  if (props.blockName === 'database') return <DatabaseCard {...props} />;
  return (
    <Suspense
      fallback={
        <Show
          when={props.blockName === 'form' && pollBodyHeight(props.previewData)}
        >
          {(height) => (
            <Card variant="raised" depth={2} class="my-2 overflow-hidden">
              <PollCardPlaceholder
                name={props.documentName}
                bodyHeight={height()}
              />
            </Card>
          )}
        </Show>
      }
    >
      <DocumentCardInner {...props} />
    </Suspense>
  );
}

function DocumentCardInner(props: DocumentCardDecoratorProps) {
  const wrapper = useContext(LexicalWrapperContext);
  const editor = () => wrapper?.editor;
  const [editable, setEditable] = createSignal(editor()?.isEditable() ?? false);
  if (wrapper) {
    onCleanup(
      wrapper.editor.registerEditableListener((value) => {
        setEditable(value);
      })
    );
  }
  const selection = () => wrapper?.selection;
  const portalMount = isInBlock() ? blockElementSignal.get : () => undefined;

  // Outside the legacy block system the markdown's host names the parent.
  const currentBlockName = useMarkdownHost() ?? useMaybeBlockName();

  const previewType = () =>
    blockNameToItemType(verifyBlockName(props.blockName));

  const { item, ItemEntityIcon, documentProperties } = useItemPreviewData(
    () => ({
      id: props.documentId,
      type: previewType(),
    })
  );

  const channelMessageId = () => {
    if (previewType() !== 'channel') return undefined;
    const messageId = props.blockParams?.[CHANNEL_PARAMS.message];
    const threadId = props.blockParams?.[CHANNEL_PARAMS.thread];
    return threadId ? threadId : messageId;
  };

  const [hasLoadedPreview, setHasLoadedPreview] = createSignal(false);

  const isSelectedAsNode = () => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  };

  const clickCardHandler = () => {
    const e = editor();
    if (!e) return;
    if (!e.isEditable()) return;
    if (isSelectedAsNode()) return;
    e.update(() => {
      const sel = $createNodeSelection();
      sel.add(props.key);
      $setSelection(sel);
    });
  };

  const [dropdownOpen, setDropdownOpen] = createSignal(false);
  const [, setContainerRef] = createSignal<HTMLDivElement>();

  const resizePreview = (height: string) => {
    editor()?.update(() => {
      $addUpdateTag(HISTORY_MERGE_TAG);
      const node = $getNodeByKey(props.key);
      if (!$isDocumentCardNode(node)) return;
      const [width] = node.getPreviewBox();
      node.setPreviewBox([width, height]);
      dispatchInternalLayoutShift(editor()!);
    });
  };

  // An embedded artifact reports its page's height, which its card fits.
  const [contentHeight, setContentHeight] = createSignal<number>();

  const previewContext: PreviewState = {
    onChangePreviewHeight: resizePreview,
    onContentHeight: setContentHeight,
    showDraftSelectorButton: true,
  };

  const initialPreviewParams = () => {
    const data = props.previewData;
    // Legacy camera data is an initial position for this preview.
    if (data && typeof data === 'object' && 'view' in data) {
      return { view: data.view };
    }
    return {};
  };

  const artifactsFlag = useFeatureFlag(enableArtifacts);
  const isArtifact = () => props.blockName === 'artifact';

  const isPreviewable = () => {
    if (!ENABLE_BLOCK_IN_BLOCK) return false;
    const i = item();
    if (!i) return false;
    if (i.loading) return false;
    if (!isAccessiblePreviewItem(i)) return false;
    const blockName = resolveBlockAlias(verifyBlockName(props.blockName));
    if (blockName === 'artifact' && !artifactsFlag().enabled) return false;
    return canNestBlock(blockName, currentBlockName);
  };

  const [previewComponent, setPreviewComponent] = createSignal<
    NonNullable<DocumentCardDecoratorProps['previewComponent']> | undefined
  >(undefined);

  // Cached previews outlive individual Lexical decorator instances, so attach
  // them to the editor lifecycle rather than the decorator lifecycle.
  const previewOwner = wrapper?.owner ?? getOwner();
  const cardOwner = getOwner();
  let disposeStaticPreview: (() => void) | undefined;
  onCleanup(() => disposeStaticPreview?.());

  const registerPreviewElement = (
    nodeId: string,
    getElement: () => JSX.Element
  ) =>
    runWithOwner(previewOwner, () => {
      let disposeOnOwnerCleanup: () => void = () => {};
      onCleanup(() => disposeOnOwnerCleanup());

      return createRoot((dispose) => {
        const element = createMemo(getElement);
        setDocumentCardPreviewComponent(nodeId, element, dispose);
        disposeOnOwnerCleanup = () => unsetDocumentCardPreviewCache(nodeId);
        return element;
      }, previewOwner);
    });

  createEffect(() => {
    if (hasLoadedPreview()) return;

    if (props.previewComponent) {
      setHasLoadedPreview(true);
      setPreviewComponent(() => props.previewComponent);
      return;
    }

    const msgId = channelMessageId();
    const shouldCreateBlockPreview = !msgId && isPreviewable();

    if (!msgId && !shouldCreateBlockPreview) return;

    let getElement: () => JSX.Element;

    if (shouldCreateBlockPreview) {
      const i = item();
      if (!i || i.loading) return;

      // The embedded block gets the card's blockParams, such as an
      // artifact's scene and props.
      const preview = createBlockInstance(
        resolveBlockAlias(verifyBlockName(props.blockName)),
        i.id,
        {
          params: { ...initialPreviewParams(), blockParams: props.blockParams },
          nested: { parentContext: previewContext },
        }
      );
      if (!preview) return;

      getElement = () => preview.element();
    } else {
      getElement = () => (
        <div class="p-2">
          <Suspense>
            <ChannelMessageThreadCard
              channelId={props.documentId}
              messageId={msgId!}
            />
          </Suspense>
        </div>
      );
    }

    const currentEditor = editor();
    // A static render (a sent message) has no editor to cache previews on:
    // the card owns its preview and disposes it with itself. So does an
    // artifact's: a moved frame reloads anyway, and a new card (after its
    // blockParams change) must build its page from the new ones.
    if (!currentEditor || isArtifact()) {
      const element = createRoot((dispose) => {
        disposeStaticPreview = dispose;
        return createMemo(getElement);
      }, cardOwner);
      setHasLoadedPreview(true);
      setPreviewComponent(() => element);
      return;
    }
    const nodeId = currentEditor.read(() => {
      const node = $getNodeByKey(props.key);
      if (!node) return;
      return $getId(node);
    });
    if (!nodeId) return;

    const noDispose = registerPreviewElement(nodeId, getElement);

    setHasLoadedPreview(true);
    setPreviewComponent(() => noDispose);
  });

  const deleteCard = () => {
    const currentEditor = editor();
    if (!currentEditor) return;
    removeNodeAndRestoreSelection(
      currentEditor,
      props.key,
      $isDocumentCardNode
    );
  };

  const convertToMention = () => {
    editor()?.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentCardNode(node)) return false;
      $convertCardToMention(node);
      return true;
    });
  };

  const canOpenInChat = () =>
    currentBlockName !== 'chat' &&
    ['write', 'pdf', 'md', 'code', 'image', 'canvas'].includes(props.blockName);

  const handleOpenInChat = () => {
    const preview = item();
    fireAndForget(
      openChatWithAgent({
        type: 'document',
        id: props.documentId,
        name: isAccessiblePreviewItem(preview)
          ? preview.name
          : props.documentName,
        fileType: verifyBlockName(props.blockName),
      }),
      'document-card'
    );
  };

  const isSplitAlreadyOpen = () =>
    !!globalSplitManager()?.getSplitByContent(
      verifyBlockName(props.blockName),
      props.documentId
    );

  const openInNewSplit = createCallback(() => {
    openDocument(props.blockName, props.documentId, props.blockParams, true);
  });

  const handleCopy = async () => {
    try {
      let hostname = window.location.hostname.replace('www.', '').toLowerCase();
      if (hostname === 'localhost') {
        hostname = 'dev.macro.com';
      }
      let link = `https://${hostname}/app/${props.blockName}/${props.documentId}`;

      if (props.blockParams && Object.keys(props.blockParams).length > 0) {
        const queryParams = new URLSearchParams(props.blockParams).toString();
        link += `?${queryParams}`;
      }
      await navigator.clipboard.writeText(link);
      return true;
    } catch (e) {
      console.error(e);
      toast.failure('Could not copy link');
      return false;
    }
  };

  createEffect(() => {
    const i = item();
    if (!i || i.loading) return;
    if (i.access === 'access') {
      editor()?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
        [props.documentId]: i.name,
      });
    } else if (i.access === 'no_access') {
      editor()?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
        [props.documentId]: 'No Access',
      });
    } else if (i.access === 'does_not_exist') {
      editor()?.dispatchCommand(UPDATE_DOCUMENT_NAME_COMMAND, {
        [props.documentId]: 'Deleted',
      });
    }
  });

  // A form fits its content (a poll is a few rows); other previews keep a
  // resizable box. An artifact fits its page until it is resized by hand.
  const resizable = () => isPreviewable() && props.blockName !== 'form';
  const [resizedByHand, setResizedByHand] = createSignal(
    isResizedByHand((props.previewBox ?? DEFAULT_PREVIEW_BOX)[1])
  );
  const fitsPage = () => isArtifact() && resizable() && !resizedByHand();
  // A box that fills the card's resized height, rather than its content's.
  const fillsCard = () => resizable() && !fitsPage();
  const embed = () => decodeEmbedSettings(props.blockParams);
  // Hiding the header lets several embedded pages read as one document.
  const showsHeader = () =>
    !(isArtifact() && isPreviewable()) || embed().showTitle;
  // A poll's body keeps the height reserved for it until its form loads.
  const pollBody = () =>
    props.blockName === 'form' ? pollBodyHeight(props.previewData) : undefined;
  const cardNoun = () => {
    if (pollBody()) return 'poll';
    return props.blockName === 'form' ? 'form' : 'item';
  };

  const [previewBoxHeight, setPreviewBoxHeight] = createSignal(
    stringifyPreviewBox(props.previewBox || DEFAULT_PREVIEW_BOX)[1]
  );

  const cardHeight = () => (fillsCard() ? previewBoxHeight() : 'auto');

  const [previewBoxRef, setPreviewBoxRef] = createSignal<HTMLDivElement | null>(
    null
  );

  const debouncedUpdatePreviewBox = debounce((size: [number, number]) => {
    editor()?.update(() => {
      const node = $getNodeByKey(props.key);
      if (!$isDocumentCardNode(node)) return false;
      node.setPreviewBox(size);
      return true;
    });
  }, 1000);

  // Native resizing changes the inline style. Keep that height in Solid before
  // selection updates can reapply the old style, then persist it to Lexical.
  createEffect(() => {
    const el = previewBoxRef();
    if (!el) return;
    const observer = new MutationObserver(() => {
      if (!resizable() || el.style.height === cardHeight()) return;
      const { width, height } = el.getBoundingClientRect();
      setPreviewBoxHeight(el.style.height);
      setResizedByHand(true);
      if (editor()) {
        dispatchInternalLayoutShift(editor()!);
      }
      debouncedUpdatePreviewBox([width, height]);
    });
    observer.observe(el, { attributes: true, attributeFilter: ['style'] });
    onCleanup(() => {
      observer.disconnect();
    });
  });

  const updateEmbed = (patch: Partial<EmbedSettings>) => {
    editor()?.update(() => {
      const node = $getNodeByKey(props.key);
      if ($isDocumentCardNode(node)) $updateArtifactEmbed(node, patch);
    });
  };

  const fitHeightToPage = () => {
    setResizedByHand(false);
    setPreviewBoxHeight(stringifyPreviewBox(DEFAULT_PREVIEW_BOX)[1]);
    editor()?.update(() => {
      const node = $getNodeByKey(props.key);
      if ($isDocumentCardNode(node)) node.setPreviewBox(DEFAULT_PREVIEW_BOX);
    });
  };

  const CardActions = (actionProps: { item: AccessiblePreviewItem }) => (
    <Dropdown open={dropdownOpen()} onOpenChange={setDropdownOpen}>
      <Dropdown.Trigger
        size="icon-sm"
        variant="ghost"
        aria-label="Document card actions"
      >
        <CardActionsIcon />
      </Dropdown.Trigger>
      <Dropdown.Content mount={portalMount()}>
        <Dropdown.Group>
          <Show when={editable()}>
            <Dropdown.Item onSelect={convertToMention}>
              <Minimize class="size-4 shrink-0" />
              <span class="flex-1 truncate">Convert to Inline Mention</span>
            </Dropdown.Item>
          </Show>
          <Show when={canOpenInChat()}>
            <Dropdown.Item onSelect={handleOpenInChat}>
              <Sparkle class="size-4 shrink-0" />
              <span class="flex-1 truncate">Ask Macro</span>
            </Dropdown.Item>
          </Show>
          <Dropdown.CopyItem
            icon={<LinkIcon class="size-4" />}
            onCopy={handleCopy}
          >
            <span class="flex-1 truncate">Copy Link</span>
          </Dropdown.CopyItem>
          <Show when={props.blockName === 'task'}>
            <Dropdown.CopyItem
              icon={<GitBranchIcon class="size-4" />}
              onCopy={() =>
                copyBranchNameToClipboard(actionProps.item.id, { silent: true })
              }
            >
              <span class="flex-1 truncate">Copy Branch Name</span>
            </Dropdown.CopyItem>
          </Show>
          <Show when={!isSplitAlreadyOpen()}>
            <Dropdown.Item onSelect={openInNewSplit}>
              <SplitIcon class="size-4 shrink-0" />
              <span class="flex-1 truncate">Open in New Split</span>
            </Dropdown.Item>
          </Show>
        </Dropdown.Group>
        <Show when={editable() && isArtifact() && isPreviewable()}>
          <ArtifactEmbedMenuItems
            documentId={props.documentId}
            blockParams={props.blockParams}
            resizedByHand={resizedByHand()}
            onChange={updateEmbed}
            onFitHeight={fitHeightToPage}
          />
        </Show>
        <Show when={editable()}>
          <Dropdown.Group>
            <Dropdown.Item onSelect={deleteCard}>
              <TrashSimple class="size-4 shrink-0" />
              <span class="flex-1 truncate">Delete</span>
            </Dropdown.Item>
          </Dropdown.Group>
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );

  const DocumentInfo = (props: {
    item: AccessiblePreviewItem;
    blockName: string;
    blockParams: DocumentCardDecoratorProps['blockParams'];
  }) => {
    return (
      <CardHeaderRow
        icon={
          <Show
            when={props.blockName === 'task'}
            fallback={<ItemEntityIcon size="xs" />}
          >
            <Suspense
              fallback={
                <LoadingSpinner class="size-4 animate-spin text-ink-muted" />
              }
            >
              <TaskPropertiesPreview
                taskId={props.item.id}
                taskName={props.item.name}
                previewProperties={documentProperties()}
                mode="status"
              />
            </Suspense>
          </Show>
        }
        title={
          <BlockLink
            id={props.item.id}
            blockOrFileName={props.blockName}
            params={props.blockParams}
          >
            <span
              role="link"
              tabIndex={0}
              class="wrap-anywhere rounded-sm hover:underline focus-visible:outline-2 focus-visible:outline-accent"
              onKeyDown={(event) => {
                if (event.key !== 'Enter') return;
                event.preventDefault();
                event.stopPropagation();
                event.currentTarget.click();
              }}
            >
              {props.item.name}
            </span>
          </BlockLink>
        }
        description={
          props.item.owner || props.item.updatedAt ? (
            <>
              <Show when={props.item.owner}>
                {(owner) =>
                  getDisplayName(tryMacroId(owner())) ||
                  owner().replace('macro|', '')
                }
              </Show>
              <Show when={props.item.owner && props.item.updatedAt}>
                {' - '}
              </Show>
              <Show when={props.item.updatedAt}>
                {(updatedAt) => formatDate(updatedAt())}
              </Show>
            </>
          ) : undefined
        }
        actions={<CardActions item={props.item} />}
      />
    );
  };

  return (
    <Card
      variant={showsHeader() ? 'raised' : 'ghost'}
      depth={2}
      ref={(el) => {
        setContainerRef(el);
        setPreviewBoxRef(el);
      }}
      contentEditable={false}
      class={cn(
        'my-2 no-select-children select-none overflow-hidden',
        isSelectedAsNode() && !channelMessageId() && 'outline-4 outline-edge',
        resizable() && 'resize-y shrink-0',
        resizable() && (isArtifact() ? 'min-h-24' : 'min-h-80'),
        !showsHeader() && 'group/card'
      )}
      style={{
        height: cardHeight(),
      }}
      onClick={(e) => {
        if (channelMessageId()) return;
        // Controls and embedded editors own their clicks and native defaults.
        if (
          e.target instanceof Element &&
          e.target.closest(
            'a, button, input, textarea, select, [role="link"], [role="button"], [role="combobox"], [data-document-card-controls]'
          )
        )
          return;
        e.preventDefault();
        clickCardHandler();
      }}
    >
      <Switch>
        <Match when={item().loading}>
          <Show
            when={pollBody()}
            fallback={
              <div class="flex flex-1 items-center justify-center p-4 text-ink-muted">
                <LoadingSpinner class="size-6 animate-spin" />
              </div>
            }
          >
            {(height) => (
              <PollCardPlaceholder
                name={props.documentName}
                bodyHeight={height()}
              />
            )}
          </Show>
        </Match>
        <Match when={matches(item(), isAccessiblePreviewItem)}>
          {(item) => (
            <TaskPropertiesPreviewProvider
              taskId={props.blockName === 'task' ? item().id : undefined}
              previewProperties={documentProperties()}
            >
              <Show
                when={showsHeader()}
                fallback={
                  <div
                    class={cn(
                      'absolute top-2 right-2 z-10 opacity-0 transition-opacity group-hover/card:opacity-100 focus-within:opacity-100 touch:opacity-100',
                      dropdownOpen() && 'opacity-100'
                    )}
                  >
                    <CardActions item={item()} />
                  </div>
                }
              >
                <DocumentInfo
                  item={item()}
                  blockName={props.blockName}
                  blockParams={props.blockParams}
                />
              </Show>
              <Show when={props.blockName === 'task'}>
                <Card.Body
                  class="shrink-0 pt-2 pl-9 [&>div]:px-0 [&>div]:pb-0"
                  data-document-card-controls
                >
                  <Suspense fallback={<div class="w-full bg-active h-4 m-2" />}>
                    <TaskPropertiesPreview
                      taskId={item().id}
                      previewProperties={documentProperties()}
                      mode="details"
                    />
                  </Suspense>
                </Card.Body>
              </Show>
              <Show when={previewComponent()}>
                <Card.Body
                  data-lexical-interactive
                  class={cn(
                    showsHeader() ? 'mx-3 mt-2 mb-3 p-0' : 'm-0 p-0',
                    fillsCard() && 'flex min-h-0 flex-1'
                  )}
                  data-document-card-controls
                >
                  <Card
                    variant={showsHeader() ? 'filled' : 'ghost'}
                    offset={1}
                    class={cn(
                      'w-full overflow-hidden rounded-lg',
                      fillsCard() && 'min-h-0 flex-1'
                    )}
                    style={{ 'min-height': pollBody() }}
                  >
                    <div
                      class={cn(
                        'relative min-w-0',
                        fillsCard() && 'min-h-0 flex-1 overflow-y-auto'
                      )}
                      style={{
                        height: fitsPage()
                          ? `${fitEmbedHeight(contentHeight())}px`
                          : undefined,
                      }}
                    >
                      <Dynamic component={previewComponent()} {...props} />
                    </div>
                  </Card>
                </Card.Body>
              </Show>
            </TaskPropertiesPreviewProvider>
          )}
        </Match>
        <Match when={matches(item(), isPreviewItemNoAccess)}>
          {(item) => (
            <div
              role="status"
              class="flex flex-1 items-center justify-center p-4 text-sm text-ink-muted"
            >
              {item().access === 'no_access'
                ? `You don’t have access to this ${cardNoun()}`
                : `This ${cardNoun()} was deleted`}
            </div>
          )}
        </Match>
      </Switch>
    </Card>
  );
}
