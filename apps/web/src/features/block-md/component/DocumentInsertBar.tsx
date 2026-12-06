import {
  ChatWithAgentIcon,
  openChatWithAgent,
} from '@app/features/chat/ChatWithAgentButton';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import {
  useActiveFloatingMenu,
  useCloseFloatingMenu,
} from '@core/component/LexicalMarkdown/context/FloatingMenuContext';
import type { MarkdownEditingSource } from '@core/component/LexicalMarkdown/editing/registerMarkdownEditing';
import { ACTIONS } from '@core/component/LexicalMarkdown/plugins/actions/actions';
import type { Action } from '@core/component/LexicalMarkdown/plugins/actions/types';
import { enableDocumentInsertBar } from '@core/constant/featureFlags';
import { stickyGate } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { autoUpdate } from '@floating-ui/dom';
import AtIcon from '@icon/system/regular/at.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import Dots from '@icon/system/regular/dots-three.svg';
import TextStyle from '@icon/system/regular/text-t.svg';
import { INSERT_TABLE_COMMAND } from '@lexical/table';
import {
  $createInlineSearchNode,
  $isInlineSearchNode,
} from '@macro-inc/lexical-core';
import { createMediaQuery } from '@solid-primitives/media';
import { Dropdown, Toolbar, Tooltip } from '@ui';
import {
  $getNodeByKey,
  $getSelection,
  $insertNodes,
  $setSelection,
  COMMAND_PRIORITY_CRITICAL,
  HISTORY_PUSH_TAG,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';
import {
  type Accessor,
  createEffect,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { Dynamic, Portal } from 'solid-js/web';
import {
  $getDocumentInsertTarget,
  $selectDocumentInsertTarget,
} from './document-insert-selection';
import { FloatingToolbarSurface } from './FloatingToolbar';
import { useMarkdownName } from './MarkdownNameProvider';

const ACTION_LABELS = {
  paragraph: 'markdownEditor.textStyleNormal',
  heading1: 'markdownEditor.textStyleHeading1',
  heading2: 'markdownEditor.textStyleHeading2',
  heading3: 'markdownEditor.textStyleHeading3',
  'list-bullet': 'markdownEditor.textStyleBulletList',
  'list-number': 'markdownEditor.textStyleNumberedList',
  'list-check': 'entityIcons.icon_check-square',
  code: 'entityIcons.icon_code',
  quote: 'entityIcons.icon_quotes',
  table: 'entityIcons.icon_table',
  image: 'entityIcons.icon_image',
} as const;

const TEXT_STYLE_IDS = [
  'paragraph',
  'heading1',
  'heading2',
  'heading3',
  'list-bullet',
  'list-number',
  'list-check',
  'code',
  'quote',
] as const;

const INSERT_ACTION_IDS = ['table', 'image', 'list-check'] as const;
const TABLE_PICKER_ID = 'table-picker-menu';
const MIN_PANE_WIDTH = 640;
const PANE_EDGE_PADDING = 8;

type InsertBarProps = {
  editor: LexicalEditor;
  column: HTMLElement;
  viewport?: HTMLElement;
  canEdit: Accessor<boolean>;
  source: MarkdownEditingSource;
  inlineMenuOpen: boolean;
};

export function DocumentInsertBar(props: InsertBarProps) {
  const flag = useFeatureFlag(enableDocumentInsertBar);
  const desktop = createMediaQuery('(pointer: fine)');
  return (
    <Show
      when={flag().enabled && desktop() && props.viewport?.parentElement}
      keyed
    >
      {(mount) => <DesktopInsertBar {...props} mount={mount} />}
    </Show>
  );
}

function DesktopInsertBar(props: InsertBarProps & { mount: HTMLElement }) {
  const editor = props.editor;
  const activeFloatingMenu = useActiveFloatingMenu();
  const closeFloatingMenu = useCloseFloatingMenu();
  // The selection popup stays mounted briefly after it releases the menu group.
  const floatingMenuVisible = stickyGate(
    () => activeFloatingMenu() !== null,
    100
  );
  const { displayName } = useMarkdownName();
  const [composerVisible, setComposerVisible] = createSignal(false);
  const [textStyleOpen, setTextStyleOpen] = createSignal(false);
  const [editorEditable, setEditorEditable] = createSignal(editor.isEditable());
  const outsideTextField = () => {
    const active = document.activeElement;
    return (
      active instanceof HTMLElement &&
      !editor.getRootElement()?.contains(active) &&
      (active.isContentEditable ||
        active instanceof HTMLInputElement ||
        active instanceof HTMLTextAreaElement)
    );
  };
  const readTarget = () => {
    const current = editor.getEditorState().read($getDocumentInsertTarget);
    return current === 'table-cell' && outsideTextField() ? 'body' : current;
  };
  const [target, setTarget] = createSignal(readTarget());
  const [paneWidth, setPaneWidth] = createSignal(0);
  const [left, setLeft] = createSignal<number>();
  const [tableLaunch, setTableLaunch] = createSignal<'pending' | 'open'>();
  const editable = () => props.canEdit() && editorEditable();
  const canEditNow = () => props.canEdit() && editor.isEditable();
  let searchKey: NodeKey | undefined;
  let appliedTextStyle = false;

  onCleanup(
    editor.registerEditableListener((value) => {
      setEditorEditable(value);
    })
  );
  const syncTarget = () => {
    setTarget(readTarget());
  };
  onCleanup(editor.registerUpdateListener(syncTarget));
  document.addEventListener('focusin', syncTarget);
  onCleanup(() => document.removeEventListener('focusin', syncTarget));
  onCleanup(
    editor.registerCommand(
      INSERT_TABLE_COMMAND,
      () =>
        tableLaunch() !== undefined &&
        (!canEditNow() || $getDocumentInsertTarget() !== 'body'),
      COMMAND_PRIORITY_CRITICAL
    )
  );

  createEffect(() => {
    const launch = tableLaunch();
    if (!launch) return;
    if (activeFloatingMenu() === TABLE_PICKER_ID) {
      if (!editable() || target() !== 'body') {
        closeFloatingMenu?.(TABLE_PICKER_ID);
        setTableLaunch(undefined);
      } else {
        setTableLaunch('open');
      }
    } else if (launch === 'open') {
      setTableLaunch(undefined);
    }
  });

  createEffect(() => {
    if (editable() || !searchKey) return;
    const key = searchKey;
    searchKey = undefined;
    editor.update(() => {
      const node = $getNodeByKey(key);
      if ($isInlineSearchNode(node)) node.remove();
    });
  });

  createEffect(() => {
    const viewport = props.viewport;
    if (!viewport) return;

    const measure = () => setPaneWidth(viewport.getBoundingClientRect().width);
    const resize = new ResizeObserver(measure);
    resize.observe(viewport);
    measure();

    const observed = new Set<Element>();
    const intersecting = new Set<Element>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const { target, isIntersecting } of entries) {
          if (!observed.has(target)) continue;
          if (isIntersecting) intersecting.add(target);
          else intersecting.delete(target);
        }
        setComposerVisible(intersecting.size > 0);
      },
      { root: viewport }
    );
    const observeComposers = () => {
      const current = new Set(
        viewport.querySelectorAll(
          '[data-entity-conversation] [data-input-layout]'
        )
      );
      for (const composer of observed) {
        if (current.has(composer)) continue;
        observer.unobserve(composer);
        observed.delete(composer);
        intersecting.delete(composer);
      }
      for (const composer of current) {
        if (observed.has(composer)) continue;
        observed.add(composer);
        observer.observe(composer);
      }
      setComposerVisible(intersecting.size > 0);
    };
    // Discussion can mount later, or replace its composer when collapsed.
    const mutations = new MutationObserver((records) => {
      if (records.some(({ target }) => !props.column.contains(target))) {
        observeComposers();
      }
    });
    mutations.observe(viewport, { childList: true, subtree: true });
    observeComposers();

    onCleanup(() => {
      resize.disconnect();
      mutations.disconnect();
      observer.disconnect();
    });
  });

  const visible = () =>
    editable() &&
    paneWidth() >= MIN_PANE_WIDTH &&
    target() !== 'blocked' &&
    !props.inlineMenuOpen &&
    !floatingMenuVisible() &&
    !composerVisible();

  createEffect(() => {
    if (!visible()) setTextStyleOpen(false);
  });

  const lookupActions = (ids: readonly (keyof typeof ACTION_LABELS)[]) =>
    ids.flatMap((id) => {
      const action = ACTIONS.find((action) => action.id === id);
      if (
        !action ||
        (action.dependencies && !props.editor.hasNodes(action.dependencies))
      )
        return [];
      return [{ action, label: ACTION_LABELS[id] }];
    });
  const styles = lookupActions(TEXT_STYLE_IDS);
  const insertActions = lookupActions(INSERT_ACTION_IDS);

  const runInEditor = (
    name: string,
    insert: () => void,
    appendBlock: boolean,
    focusBody = false
  ) => {
    if (!canEditNow() || !visible()) return false;
    const currentTarget = readTarget();
    if (
      currentTarget === 'blocked' ||
      (name === 'table' && currentTarget === 'table-cell')
    )
      return false;

    // Focus can create a DOM caret even when the document had none.
    const outsideField = outsideTextField();
    const focusEditor = focusBody || outsideField;
    const selection =
      focusBody && !outsideField
        ? editor.getEditorState().read(() => $getSelection()?.clone() ?? null)
        : null;
    const root = editor.getRootElement();
    const movedFocus = focusEditor && document.activeElement !== root;
    if (movedFocus) root?.focus({ preventScroll: true });

    const apply = () => {
      if (!canEditNow() || !visible()) return false;
      let ran = false;
      const interaction = beginInteraction('doc.insert_bar', {
        attributes: { 'document.id': props.source.id, 'editor.action': name },
      });
      try {
        interaction.span.run(() => {
          editor.update(
            () => {
              if (!canEditNow() || $getDocumentInsertTarget() === 'blocked')
                return;
              if (focusEditor) $setSelection(selection);
              $selectDocumentInsertTarget(appendBlock);
              insert();
              ran = true;
            },
            { discrete: true, tag: HISTORY_PUSH_TAG }
          );
        });
      } finally {
        interaction.end();
      }
      return ran;
    };
    if (name === 'more' && movedFocus) {
      // The slash menu settles its document focusout handler in a microtask.
      queueMicrotask(apply);
      return true;
    }
    return apply();
  };

  const runAction = (action: Action, appendBlock: boolean, focusBody = false) =>
    runInEditor(
      action.id,
      () => {
        if (action.id === 'table') setTableLaunch('pending');
        action.action(editor, {
          sourceDocumentId: props.source.id,
          sourceBlockName: props.source.blockName,
          disableMentionTracking: !props.source.trackMentions,
        });
        if (action.id === 'table') {
          // The shared action queues its command, and the picker opens on
          // the following task. Clear ownership if the request was declined.
          queueMicrotask(() => {
            setTimeout(() => {
              if (tableLaunch() === 'pending') setTableLaunch(undefined);
            }, 0);
          });
        }
      },
      appendBlock,
      focusBody
    );

  const openInlineMenu = (trigger: '@' | '/') =>
    runInEditor(
      trigger === '@' ? 'mention' : 'more',
      () => {
        // The inline search plugins handle positioning, filtering and selection.
        // An explicit button can open the menu even in the middle of a word.
        const search = $createInlineSearchNode(trigger);
        searchKey = search.getKey();
        $insertNodes([search]);
      },
      trigger === '/',
      true
    );

  const askMacro = () => {
    if (
      !canEditNow() ||
      !visible() ||
      editor.getEditorState().read($getDocumentInsertTarget) === 'blocked'
    )
      return;

    const interaction = beginInteraction('doc.insert_bar', {
      attributes: {
        'document.id': props.source.id,
        'editor.action': 'ask-macro',
      },
    });
    try {
      fireAndForget(
        interaction.span.run(() =>
          openChatWithAgent({
            type: 'document',
            id: props.source.id,
            name: displayName() ?? '',
            fileType: 'md',
          })
        ),
        'markdown-insert-bar-ask-macro'
      );
    } finally {
      interaction.end();
    }
  };

  const trackColumn = (element: HTMLDivElement) => {
    const update = () => {
      const column = props.column.getBoundingClientRect();
      const viewport = props.mount.getBoundingClientRect();
      const center = column.left + column.width / 2 - viewport.left;
      const min = element.offsetWidth / 2 + PANE_EDGE_PADDING;
      setLeft(Math.max(min, Math.min(center, viewport.width - min)));
    };
    onMount(() => {
      onCleanup(
        autoUpdate(props.column, element, update, { ancestorScroll: false })
      );
    });
  };

  return (
    <Show when={visible()}>
      <Portal mount={props.mount}>
        <div
          ref={trackColumn}
          class="absolute bottom-4 z-user-highlight w-max max-w-[calc(100%-16px)] -translate-x-1/2"
          style={{ left: `${left() ?? 0}px` }}
        >
          <Dropdown
            placement="top-start"
            modal={false}
            open={textStyleOpen()}
            onOpenChange={setTextStyleOpen}
          >
            <FloatingToolbarSurface
              aria-label={t('markdownEditor.insertIntoDocument')}
              class="max-w-full flex-wrap"
              onPointerDown={(event) => {
                if (event.button === 0) event.preventDefault();
              }}
              onMouseDown={(event) => {
                if (event.button === 0) event.preventDefault();
              }}
            >
              <Tooltip.Root disabled={textStyleOpen()}>
                <Tooltip.Trigger
                  as={Dropdown.Trigger}
                  variant="ghost"
                  aria-label={t('markdownEditor.textStyle')}
                >
                  <TextStyle class="size-4" />
                  <CaretDown
                    aria-hidden="true"
                    class="size-3 transition-transform motion-reduce:transition-none"
                    classList={{ 'rotate-180': !textStyleOpen() }}
                  />
                </Tooltip.Trigger>
                <Tooltip.Portal>
                  <Tooltip.Content>
                    {t('markdownEditor.changeBlockFormatting')}
                  </Tooltip.Content>
                </Tooltip.Portal>
              </Tooltip.Root>
              <For each={insertActions}>
                {({ action, label }) => (
                  <Toolbar.Button
                    disabled={
                      textStyleOpen() ||
                      (action.id === 'table' && target() === 'table-cell')
                    }
                    onClick={() => {
                      const checklist = action.id === 'list-check';
                      runAction(action, checklist, !checklist);
                    }}
                  >
                    {t(label)}
                  </Toolbar.Button>
                )}
              </For>
              <Toolbar.Button
                size="icon-sm"
                aria-label={t('channelComposer.mention')}
                tooltip={t('markdownEditor.searchMentions')}
                disabled={textStyleOpen()}
                onClick={() => openInlineMenu('@')}
              >
                <AtIcon class="size-4" />
              </Toolbar.Button>
              <Toolbar.Button
                size="icon-sm"
                aria-label={t('nav.more')}
                tooltip={t('markdownEditor.browseInsertCommands')}
                disabled={textStyleOpen()}
                onClick={() => openInlineMenu('/')}
              >
                <Dots class="size-4" />
              </Toolbar.Button>
              <Toolbar.Divider />
              <Toolbar.Button disabled={textStyleOpen()} onClick={askMacro}>
                <ChatWithAgentIcon class="size-4 text-accent-ink" />
                {t('entityActions.askMacro')}
              </Toolbar.Button>
            </FloatingToolbarSurface>
            <Dropdown.Content
              onCloseAutoFocus={(event) => {
                if (appliedTextStyle) {
                  event.preventDefault();
                  if (canEditNow()) editor.focus();
                }
                appliedTextStyle = false;
              }}
            >
              <Dropdown.Group>
                <For each={styles}>
                  {({ action, label }) => (
                    <Dropdown.Item
                      onSelect={() => {
                        appliedTextStyle = runAction(action, true, true);
                      }}
                    >
                      <Dynamic component={action.icon} class="size-4" />
                      {t(label)}
                    </Dropdown.Item>
                  )}
                </For>
              </Dropdown.Group>
            </Dropdown.Content>
          </Dropdown>
        </div>
      </Portal>
    </Show>
  );
}
