import {
  ChatWithAgentIcon,
  openChatWithAgent,
} from '@app/features/chat/ChatWithAgentButton';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { useActiveFloatingMenu } from '@core/component/LexicalMarkdown/context/FloatingMenuContext';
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
import { $createInlineSearchNode } from '@macro-inc/lexical-core';
import { createMediaQuery } from '@solid-primitives/media';
import { Dropdown, Toolbar } from '@ui';
import { $insertNodes, HISTORY_PUSH_TAG, type LexicalEditor } from 'lexical';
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
import { $selectDocumentInsertTarget } from './document-insert-selection';
import { FloatingToolbarSurface } from './FloatingToolbar';
import { useMarkdownName } from './MarkdownNameProvider';

const ACTION_LABELS = {
  paragraph: 'markdownEditor.normalText',
  heading1: 'markdownEditor.headingOne',
  heading2: 'markdownEditor.headingTwo',
  heading3: 'markdownEditor.headingThree',
  'list-bullet': 'markdownEditor.bulletList',
  'list-number': 'markdownEditor.numberedList',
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
  const desktop = createMediaQuery('(min-width: 640px) and (pointer: fine)');
  return (
    <Show
      when={
        flag().enabled &&
        props.canEdit() &&
        desktop() &&
        props.viewport?.parentElement
      }
      keyed
    >
      {(mount) => <DesktopInsertBar {...props} mount={mount} />}
    </Show>
  );
}

function DesktopInsertBar(props: InsertBarProps & { mount: HTMLElement }) {
  const activeFloatingMenu = useActiveFloatingMenu();
  // The selection popup stays mounted briefly after it releases the menu group.
  const floatingMenuVisible = stickyGate(
    () => activeFloatingMenu() !== null,
    100
  );
  const { displayName } = useMarkdownName();
  const [composerVisible, setComposerVisible] = createSignal(false);
  const [textStyleOpen, setTextStyleOpen] = createSignal(false);
  const [left, setLeft] = createSignal<number>();
  let appliedTextStyle = false;

  createEffect(() => {
    const viewport = props.viewport;
    if (!viewport) return;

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
      mutations.disconnect();
      observer.disconnect();
    });
  });

  const visible = () =>
    !props.inlineMenuOpen && !floatingMenuVisible() && !composerVisible();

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
    appendBlock: boolean
  ) => {
    const editor = props.editor;
    if (!props.canEdit() || !editor.isEditable()) return;

    const interaction = beginInteraction('doc.insert_bar', {
      attributes: { 'document.id': props.source.id, 'editor.action': name },
    });
    try {
      interaction.span.run(() => {
        editor.update(
          () => {
            $selectDocumentInsertTarget(appendBlock);
            insert();
          },
          { discrete: true, tag: HISTORY_PUSH_TAG }
        );
      });
    } finally {
      interaction.end();
    }
  };

  const runAction = (action: Action, appendBlock: boolean) =>
    runInEditor(
      action.id,
      () =>
        action.action(props.editor, {
          sourceDocumentId: props.source.id,
          sourceBlockName: props.source.blockName,
          disableMentionTracking: !props.source.trackMentions,
        }),
      appendBlock
    );

  const openInlineMenu = (trigger: '@' | '/') =>
    runInEditor(
      trigger === '@' ? 'mention' : 'more',
      () => {
        // The inline search plugins handle positioning, filtering and selection.
        // An explicit button can open the menu even in the middle of a word.
        $insertNodes([$createInlineSearchNode(trigger)]);
      },
      trigger === '/'
    );

  const askMacro = () => {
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
      setLeft(column.left + column.width / 2 - viewport.left);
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
          class="absolute bottom-4 z-user-highlight w-max -translate-x-1/2"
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
              class={textStyleOpen() ? 'invisible' : undefined}
              onPointerDown={(event) => {
                if (event.button === 0) event.preventDefault();
              }}
              onMouseDown={(event) => {
                if (event.button === 0) event.preventDefault();
              }}
            >
              <Dropdown.Trigger
                variant="ghost"
                aria-label={t('markdownEditor.textStyle')}
              >
                <TextStyle class="size-4" />
                <CaretDown class="size-3" />
              </Dropdown.Trigger>
              <For each={insertActions}>
                {({ action, label }) => (
                  <Toolbar.Button
                    onClick={() =>
                      runAction(action, action.id === 'list-check')
                    }
                  >
                    {t(label)}
                  </Toolbar.Button>
                )}
              </For>
              <Toolbar.Button
                size="icon-sm"
                aria-label={t('channelComposer.mention')}
                tooltip={t('markdownEditor.searchMentions')}
                onClick={() => openInlineMenu('@')}
              >
                <AtIcon class="size-4" />
              </Toolbar.Button>
              <Toolbar.Button
                size="icon-sm"
                aria-label={t('nav.more')}
                tooltip={t('markdownEditor.browseInsertCommands')}
                onClick={() => openInlineMenu('/')}
              >
                <Dots class="size-4" />
              </Toolbar.Button>
              <Toolbar.Divider />
              <Toolbar.Button onClick={askMacro}>
                <ChatWithAgentIcon class="size-4 text-accent-ink" />
                {t('entityActions.askMacro')}
              </Toolbar.Button>
            </FloatingToolbarSurface>
            <Dropdown.Content
              onCloseAutoFocus={(event) => {
                if (appliedTextStyle) event.preventDefault();
                appliedTextStyle = false;
              }}
            >
              <Dropdown.Group>
                <For each={styles}>
                  {({ action, label }) => (
                    <Dropdown.Item
                      onSelect={() => {
                        appliedTextStyle = true;
                        runAction(action, true);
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
