import { t } from '@app/lib/i18n';
import { IS_MAC } from '@core/constant/isMac';
import CaretDown from '@icon/system/regular/caret-down.svg';
import { $findMatchingParent, mergeRegister } from '@lexical/utils';
import {
  $createDetailsNode,
  $createDetailsSummaryNode,
  $insertAfterDetailsSummary,
  $isDetailsNode,
  $isDetailsSummaryNode,
  $normalizeDetailsChildren,
  $normalizeDetailsSummary,
  $unwrapDetailsOnBackspace,
  COLLAB_SELECTION_TAG,
  DETAILS_CHEVRON_CLASS,
  DetailsNode,
  DetailsSummaryNode,
} from '@macro-inc/lexical-core';
import { Button, cn } from '@ui';
import {
  $addUpdateTag,
  $createTextNode,
  $getNodeByKey,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  COMMAND_PRIORITY_EDITOR,
  COMMAND_PRIORITY_LOW,
  COMMAND_PRIORITY_NORMAL,
  createCommand,
  DELETE_CHARACTER_COMMAND,
  HISTORY_PUSH_TAG,
  INSERT_PARAGRAPH_COMMAND,
  KEY_ENTER_COMMAND,
  type LexicalEditor,
  type LexicalNode,
  type NodeKey,
  type RangeSelection,
  SKIP_DOM_SELECTION_TAG,
  SKIP_SCROLL_INTO_VIEW_TAG,
  stopLexicalPropagation,
} from 'lexical';
import { type Accessor, Show } from 'solid-js';
import { createStore, type SetStoreFunction } from 'solid-js/store';
import { Portal } from 'solid-js/web';
import { $selectedTopBlocks } from '../callout/calloutSelection';
import {
  type AccessoryStore,
  nodeAccessoryPlugin,
} from '../node-accessory/nodeAccessoryPlugin';
import {
  $deletionCrossesClosedToggle,
  $isPageBlock,
  $moveHiddenSelectionToTitles,
  $selectionIsAtPageLevel,
} from './toggleSelection';

export const INSERT_TOGGLE_COMMAND = createCommand<void>(
  'INSERT_TOGGLE_COMMAND'
);

function $turnSelectionIntoToggle(selection: RangeSelection): boolean {
  if (!$selectionIsAtPageLevel(selection)) return false;
  const blocks = $selectedTopBlocks(selection);
  if (!blocks.every($isPageBlock)) return false;
  const [first, ...rest] = blocks;
  if (!first || ($isDetailsNode(first) && rest.length === 0)) return false;

  const details = $createDetailsNode(true);
  const summary = $createDetailsSummaryNode();
  first.insertBefore(details);
  details.append(summary);
  if (
    $isElementNode(first) &&
    first.getChildren().every((child) => child.isInline())
  ) {
    summary.append(...first.getChildren());
    first.remove();
  } else {
    // Keep structures such as lists, tables and media intact in the body.
    const title = first.getTextContent().replace(/\s*\n\s*/g, ' ');
    if (title) summary.append($createTextNode(title));
    details.append(first);
  }
  details.append(...rest);
  summary.selectEnd();
  return true;
}

function $toggleDetails(details: DetailsNode): void {
  const selection = $getSelection();
  const summary = details.getFirstChild();
  const inBody = (node: LexicalNode) =>
    details.isParentOf(node) &&
    !summary?.is(node) &&
    !summary?.isParentOf(node);

  if (
    details.isOpen() &&
    $isDetailsSummaryNode(summary) &&
    $isRangeSelection(selection) &&
    (inBody(selection.anchor.getNode()) || inBody(selection.focus.getNode()))
  ) {
    summary.selectEnd();
  } else {
    $addUpdateTag(SKIP_DOM_SELECTION_TAG);
  }
  $addUpdateTag(HISTORY_PUSH_TAG);
  details.toggleOpen();
}

type TogglePluginProps = {
  accessories: AccessoryStore;
  setAccessories: SetStoreFunction<AccessoryStore>;
  isEditable: Accessor<boolean>;
};

const keepEditorFocus = (event: Event) => event.preventDefault();

export function togglePlugin(props: TogglePluginProps) {
  return (editor: LexicalEditor) => {
    if (!editor.hasNodes([DetailsNode, DetailsSummaryNode])) return () => {};
    const [states, setStates] = createStore<Partial<Record<NodeKey, boolean>>>(
      {}
    );
    const chevrons = nodeAccessoryPlugin({
      klass: DetailsNode,
      store: props.accessories,
      setStore: props.setAccessories,
      component: (accessory) => {
        const mount = accessory.ref.querySelector<HTMLElement>(
          `:scope > .${DETAILS_CHEVRON_CLASS}`
        );
        if (!mount) return null;
        const open = () => states[accessory.key] === true;
        const label = () =>
          open()
            ? t('markdownEditor.collapseToggle')
            : t('markdownEditor.expandToggle');
        const caret = () => (
          <CaretDown
            aria-hidden="true"
            class={cn(
              'size-4 text-ink-extra-muted transition-transform duration-150 motion-reduce:transition-none',
              !open() && '-rotate-90'
            )}
          />
        );
        return (
          <Portal mount={mount}>
            <Show when={props.isEditable()} fallback={caret()}>
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label={label()}
                aria-expanded={open()}
                // Composer shells pass events only to marked controls.
                data-lexical-interactive
                data-block-control
                tooltip={{ content: label(), shortcut: 'cmd+enter' }}
                on:keydown={stopLexicalPropagation}
                on:keyup={stopLexicalPropagation}
                onPointerDown={keepEditorFocus}
                onMouseDown={keepEditorFocus}
                onClick={() => {
                  if (!props.isEditable()) return;
                  editor.update(() => {
                    const details = $getNodeByKey(accessory.key);
                    if ($isDetailsNode(details)) $toggleDetails(details);
                  });
                }}
              >
                {caret()}
              </Button>
            </Show>
          </Portal>
        );
      },
    });

    return mergeRegister(
      chevrons(editor),
      editor.registerUpdateListener(({ tags }) => {
        if (!tags.has(COLLAB_SELECTION_TAG)) return;
        editor.update(() => {
          const selection = $getSelection();
          if (
            !$isRangeSelection(selection) ||
            !$moveHiddenSelectionToTitles(selection)
          )
            return;
          $addUpdateTag(COLLAB_SELECTION_TAG);
          $addUpdateTag(SKIP_SCROLL_INTO_VIEW_TAG);
          if (tags.has(SKIP_DOM_SELECTION_TAG))
            $addUpdateTag(SKIP_DOM_SELECTION_TAG);
        });
      }),
      editor.registerMutationListener(
        DetailsNode,
        (mutations) => {
          editor.getEditorState().read(() => {
            for (const key of mutations.keys()) {
              const details = $getNodeByKey(key);
              setStates(
                key,
                $isDetailsNode(details) ? details.isOpen() : undefined
              );
            }
          });
        },
        { skipInitialization: false }
      ),
      editor.registerNodeTransform(DetailsNode, $normalizeDetailsChildren),
      editor.registerNodeTransform(
        DetailsSummaryNode,
        $normalizeDetailsSummary
      ),
      editor.registerCommand(
        INSERT_PARAGRAPH_COMMAND,
        () => {
          if (!props.isEditable()) return false;
          const selection = $getSelection();
          return (
            $isRangeSelection(selection) &&
            $insertAfterDetailsSummary(selection)
          );
        },
        COMMAND_PRIORITY_LOW
      ),
      editor.registerCommand(
        DELETE_CHARACTER_COMMAND,
        (isBackward) => {
          if (!props.isEditable()) return false;
          const selection = $getSelection();
          return (
            $isRangeSelection(selection) &&
            ((isBackward && $unwrapDetailsOnBackspace(selection)) ||
              $deletionCrossesClosedToggle(selection, isBackward))
          );
        },
        COMMAND_PRIORITY_LOW
      ),
      editor.registerCommand(
        KEY_ENTER_COMMAND,
        (event) => {
          if (!event || event.shiftKey || event.altKey || !props.isEditable())
            return false;
          if (!(IS_MAC ? event.metaKey : event.ctrlKey)) return false;
          const selection = $getSelection();
          if (!$isRangeSelection(selection) || !selection.isCollapsed())
            return false;
          const anchor = selection.anchor.getNode();
          // A heading inside this toggle is below the page-level fold plan.
          const details = $findMatchingParent(anchor, $isDetailsNode);
          if (!details) return false;
          event.preventDefault();
          $toggleDetails(details);
          return true;
        },
        COMMAND_PRIORITY_NORMAL
      ),
      editor.registerCommand(
        INSERT_TOGGLE_COMMAND,
        () => {
          if (!props.isEditable()) return false;
          const selection = $getSelection();
          return (
            $isRangeSelection(selection) && $turnSelectionIntoToggle(selection)
          );
        },
        COMMAND_PRIORITY_EDITOR
      )
    );
  };
}
