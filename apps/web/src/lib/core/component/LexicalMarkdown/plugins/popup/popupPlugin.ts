import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { $convertFromMarkdownString } from '@lexical/markdown';
import {
  $isTableCellNode,
  $isTableNode,
  $isTableSelection,
  type TableSelection,
} from '@lexical/table';
import { $findMatchingParent, mergeRegister } from '@lexical/utils';
import { ALL_TRANSFORMERS } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $getEditor,
  $getNearestNodeFromDOMNode,
  $getNodeByKey,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $isRootNode,
  $onUpdate,
  type BaseSelection,
  COMMAND_PRIORITY_CRITICAL,
  COMMAND_PRIORITY_NORMAL,
  createCommand,
  type LexicalCommand,
  type LexicalEditor,
  type RangeSelection,
  SELECT_ALL_COMMAND,
  SELECTION_CHANGE_COMMAND,
} from 'lexical';
import { batch } from 'solid-js';
import { $elementNodeToMarkdown } from '../../utils';
import { mapRegisterDelete, registerRootEventListener } from '../shared';
import type { EnhancedSelection } from './types';

export const POPUP_REPLACE_TEXT: LexicalCommand<string> =
  createCommand('POPUP_REPLACE_TEXT');

export const HIGHLIGHT_SELECTED_NODES: LexicalCommand<void> = createCommand(
  'HIGHLIGHT_SELECTED_NODES'
);

export const REMOVE_HIGHLIGHT_SELECTED_NODES: LexicalCommand<void> =
  createCommand('REMOVE_HIGHLIGHT_SELECTED_NODES');

export const RECOMPUTE_SELECTION_RECT: LexicalCommand<void> = createCommand(
  'RECOMPUTE_SELECTION_RECT'
);

/**
 * Sent just before code selects text the person did not select, such as a
 * restored draft's: the popup stays closed while that selection is current,
 * until the person changes it or selects all.
 */
export const SELECTION_FROM_CODE_COMMAND: LexicalCommand<void> = createCommand(
  'SELECTION_FROM_CODE_COMMAND'
);

type PopupPluginProps = {
  setIsPopupVisible: (value: boolean) => boolean;
  setSelection: (value: any) => void;
  /**
   * Lets the host show the popup for an empty (collapsed) range selection it
   * cares about — e.g. a caret inside a comment mark. Runs in a lexical read
   * context. Without it, empty selections never show the popup.
   */
  $allowEmptySelection?: (selection: RangeSelection) => boolean;
};

/** The element of the table that `start` (a DOM node) sits in, if any. */
function $tableElementAround(start: Node): HTMLElement | null {
  const node = $getNearestNodeFromDOMNode(start);
  const table = node && $findMatchingParent(node, $isTableNode);
  return table ? $getEditor().getElementByKey(table.getKey()) : null;
}

/**
 * Inside a table the toolbar must not cover the table's own cells, so the rect
 * it floats above starts at the top edge of the table the selection starts in.
 * The rect still ends at the selection, so with no room above the toolbar
 * drops below the selection.
 */
function $extendToTableTop(rect: DOMRect, start: Node): DOMRect {
  const table = $tableElementAround(start);
  if (!table) return rect;
  const top = table.getBoundingClientRect().top;
  if (top >= rect.top) return rect;
  return new DOMRect(rect.left, top, rect.width, rect.bottom - top);
}

/** The DOM selection's rect, extended to the top of a table it starts in. */
function $rangeRect(domSelection: Selection): DOMRect {
  const range = domSelection.getRangeAt(0);
  return $extendToTableTop(range.getBoundingClientRect(), range.startContainer);
}

function $tableSelectionToRect(selection: TableSelection) {
  const nodes = selection.getNodes();
  const tableCells = nodes.filter($isTableCellNode);
  if (tableCells.length === 0) return null;

  const cellElements = tableCells
    .map((cell) => $getEditor().getElementByKey(cell.getKey()))
    .filter(Boolean) as HTMLElement[];
  if (cellElements.length === 0) return null;

  const firstCell = cellElements[0];
  const lastCell = cellElements[cellElements.length - 1];
  const firstRect = firstCell.getBoundingClientRect();
  const lastRect = lastCell.getBoundingClientRect();

  return $extendToTableTop(
    new DOMRect(
      firstRect.left,
      firstRect.top,
      lastRect.right - firstRect.left,
      lastRect.bottom - firstRect.top
    ),
    firstCell
  );
}

function $enhanceTableSelection(
  selection: TableSelection
): EnhancedSelection | null {
  const rect = $tableSelectionToRect(selection);
  if (!rect) return null;
  return {
    type: 'table',
    rect,
    lexicalSelection: selection,
    text: selection.getTextContent(),
    nodeText: '',
  };
}

function $enhanceRangeSelection(
  selection: RangeSelection
): EnhancedSelection | null {
  const domSelection = window.getSelection();
  if (!domSelection || domSelection.rangeCount === 0) return null;
  const rect = $rangeRect(domSelection);

  let selectedNodes = selection.getNodes().map((node) => {
    return node.getKey();
  });
  const rootChildNodes = $getSelectedRootChildNodes(
    selectedNodes,
    $getEditor()
  );

  let combinedMarkdown = '';
  for (const nodeKey of rootChildNodes) {
    const node = $getNodeByKey(nodeKey, $getEditor().getEditorState());
    if (!node || !$isElementNode(node)) {
      return null;
    }
    combinedMarkdown += `${$elementNodeToMarkdown(node, 'internal')}\n\n\n\n`;
  }
  return {
    type: 'range',
    rect,
    lexicalSelection: selection,
    text: selection.getTextContent(),
    nodeText: combinedMarkdown,
    domSelection,
  };
}

function $getSelectedRootChildNodes(
  selectedNodes: string[],
  editor: LexicalEditor
) {
  let rootChildNodes = new Set<string>();
  while (selectedNodes.length > 0) {
    let newSelectedNodes: string[] = [];
    for (const nodeKey of selectedNodes) {
      const node = $getNodeByKey(nodeKey);
      if (!node) {
        continue;
      }
      if (!rootChildNodes.has(nodeKey) && $isRootNode(node.getParent())) {
        rootChildNodes.add(nodeKey);
      }

      const parent = $getNodeByKey(
        nodeKey,
        editor.getEditorState()
      )?.getParent();
      if (parent) {
        newSelectedNodes.push(parent.getKey());
      }
    }
    selectedNodes = newSelectedNodes;
  }
  return rootChildNodes;
}

function $updateDomRectInSelction(
  selection: EnhancedSelection
): EnhancedSelection {
  let newRect: DOMRect | null = null;
  if (selection.type === 'table') {
    newRect = $tableSelectionToRect(selection.lexicalSelection);
  }
  // iOS clears the DOM selection when focus leaves the editor.
  if (selection.type === 'range' && selection.domSelection.rangeCount > 0) {
    newRect = $rangeRect(selection.domSelection);
  }
  if (newRect) {
    return { ...selection, rect: newRect };
  }
  return selection;
}

/**
 * A range selection's ends as offsets into the editor's text, and the text it
 * covers, which stay put when formatting splits or merges its text nodes.
 */
function $textRange(selection: BaseSelection | null) {
  if (!$isRangeSelection(selection)) return null;
  const nodes = $getRoot().getAllTextNodes();
  const offsets: number[] = [];
  for (const point of [selection.anchor, selection.focus]) {
    if (point.type !== 'text') return null;
    let offset = 0;
    const node = nodes.find((text) => {
      if (text.getKey() === point.key) return true;
      offset += text.getTextContentSize();
      return false;
    });
    if (!node) return null;
    offsets.push(offset + point.offset);
  }
  return {
    anchor: offsets[0],
    focus: offsets[1],
    text: selection.getTextContent(),
  };
}

function registerPopupPlugin(editor: LexicalEditor, props: PopupPluginProps) {
  let cachedLastSelection: EnhancedSelection | null = null;
  // `held` from a selection made by code until the person presses a key or
  // the pointer in the editor, then `released` until the selection changes.
  let selectionFromCode: 'held' | 'released' | undefined;
  let codeSelection: ReturnType<typeof $textRange> = null;
  const release = () => {
    if (selectionFromCode === 'held') selectionFromCode = 'released';
  };
  const forgetCodeSelection = () => {
    selectionFromCode = undefined;
    codeSelection = null;
  };

  /** Whether the selection is still the one code made. */
  function $isCodeSelection(selection: BaseSelection | null) {
    if (selectionFromCode === undefined) return false;
    if (selectionFromCode === 'held') {
      // Lexical reads the selection back from the DOM; keep its reading.
      codeSelection = $textRange(selection);
      return true;
    }
    if (codeSelection) {
      const range = $textRange(selection);
      if (
        range &&
        range.anchor === codeSelection.anchor &&
        range.focus === codeSelection.focus &&
        range.text === codeSelection.text
      ) {
        return true;
      }
    }
    forgetCodeSelection();
    return false;
  }

  function $validateAndSetSelection(selection: BaseSelection) {
    if ($isTableSelection(selection)) {
      // Touch cell selections get their own action bar
      // (TableSelectionActionBar); the popup would stack on top of it.
      // No text-length gate: empty cells can still be merged.
      if (isTouchDevice()) return null;
      return $enhanceTableSelection(selection);
    }

    if (!$isRangeSelection(selection)) {
      return null;
    }

    if (
      selection.getTextContent().length === 0 &&
      !props.$allowEmptySelection?.(selection)
    ) {
      return null;
    }

    return $enhanceRangeSelection(selection);
  }

  return mergeRegister(
    editor.registerCommand(
      SELECTION_FROM_CODE_COMMAND,
      () => {
        selectionFromCode = 'held';
        codeSelection = null;
        props.setIsPopupVisible(false);
        cachedLastSelection = null;
        return false;
      },
      COMMAND_PRIORITY_NORMAL
    ),
    registerRootEventListener(editor, 'keydown', release, true),
    registerRootEventListener(editor, 'pointerdown', release, true),
    // Selecting all of a selection made by code changes nothing, so no
    // selection change would follow to show the popup.
    editor.registerCommand(
      SELECT_ALL_COMMAND,
      () => {
        if (selectionFromCode === undefined) return false;
        forgetCodeSelection();
        $onUpdate(() =>
          editor.dispatchCommand(SELECTION_CHANGE_COMMAND, undefined)
        );
        return false;
      },
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerCommand(
      SELECTION_CHANGE_COMMAND,
      () => {
        return batch(() => {
          props.setIsPopupVisible(false);
          cachedLastSelection = null;
          const selection = $getSelection();
          if ($isCodeSelection(selection)) return false;
          if (!selection) return false;

          const enhancedSelection = $validateAndSetSelection(selection);
          if (!enhancedSelection) return false;

          const success = props.setIsPopupVisible(true);
          if (success) {
            cachedLastSelection = enhancedSelection;
            props.setSelection({ ...enhancedSelection });
            return true;
          }
          return false;
        });
      },
      COMMAND_PRIORITY_NORMAL
    ),
    mapRegisterDelete(
      editor,
      () => {
        props.setIsPopupVisible(false);
        return false;
      },
      COMMAND_PRIORITY_CRITICAL
    ),
    editor.registerCommand(
      POPUP_REPLACE_TEXT,
      (markdownText: string) => {
        let newNodeKeys: string[] = [];
        editor.update(() => {
          const selection = $getSelection();
          if (!$isTableSelection(selection) && $isRangeSelection(selection)) {
            const rootChildNodes = $getSelectedRootChildNodes(
              selection.getNodes().map((node) => {
                return node.getKey();
              }),
              editor
            );

            // @danielkweon - this is a hacky solution
            // this works for now, but ideally we wont be creating / deleting nodes off the editor
            // also, this may become an issue when range selections can skip nodes
            const arr = Array.from(rootChildNodes);
            if (!arr) {
              return false;
            }

            const lastNodeKey = arr[arr.length - 1];
            if (!lastNodeKey) {
              return false;
            }

            const lastNode = $getNodeByKey(
              lastNodeKey,
              editor.getEditorState()
            );
            if (!lastNode) {
              return false;
            }

            const shadowNode = $createParagraphNode();
            lastNode.insertAfter(shadowNode);

            rootChildNodes.forEach((nodeKey: string) => {
              const node = $getNodeByKey(nodeKey, editor.getEditorState());
              if (node) {
                node.remove();
              }
            });

            $convertFromMarkdownString(
              markdownText,
              ALL_TRANSFORMERS,
              shadowNode,
              false,
              false
            );

            const newChildren = shadowNode.getChildren();
            newChildren.reverse().forEach((node) => {
              shadowNode.insertAfter(node);
              const nodeKey = node.getKey();
              newNodeKeys.push(nodeKey);
            });
            shadowNode.remove();
          }
        });

        // coordinate these timeouts with the respective css transition times
        setTimeout(() => {
          editor.read(() => {
            for (const key of newNodeKeys) {
              const element = editor.getElementByKey(key);

              if (element) {
                element.classList.add(
                  'md-highlight-replaced-nodes-background-color'
                );

                setTimeout(() => {
                  element.style.transition = `background-color 1.3s ease`;
                  element.classList.remove(
                    'md-highlight-replaced-nodes-background-color'
                  );
                  setTimeout(() => {
                    element.style.transition = `none`;
                  }, 1400);
                }, 1700);
              }
            }
          });
        }, 0);
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    ),
    editor.registerCommand(
      HIGHLIGHT_SELECTED_NODES,
      () => {
        editor.read(() => {
          const selection = $getSelection();
          if (!$isTableSelection(selection) && $isRangeSelection(selection)) {
            const rootChildNodes = $getSelectedRootChildNodes(
              selection.getNodes().map((node) => {
                return node.getKey();
              }),
              editor
            );
            for (const nodeKey of rootChildNodes) {
              const node = $getNodeByKey(nodeKey, editor.getEditorState());

              // faintly light up the background of the lexical node
              if (node) {
                const element = editor.getElementByKey(nodeKey);
                if (element) {
                  element.classList.add('md-highlight-selected-nodes');
                }
              }
            }
          }
        });
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    ),
    editor.registerCommand(
      REMOVE_HIGHLIGHT_SELECTED_NODES,
      () => {
        editor.read(() => {
          const rootChildNodes = $getRoot().getChildren();
          for (const node of rootChildNodes) {
            const nodeKey = node.getKey();
            const element = editor.getElementByKey(nodeKey);
            if (element) {
              if (element.classList.contains('md-highlight-selected-nodes')) {
                setTimeout(() => {
                  element.classList.remove('md-highlight-selected-nodes');
                }, 100);
              }
            }
          }
        });
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    ),
    editor.registerCommand(
      RECOMPUTE_SELECTION_RECT,
      () => {
        if (cachedLastSelection) {
          props.setSelection($updateDomRectInSelction(cachedLastSelection));
        }
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    )
  );
}

export function popupPlugin(props: PopupPluginProps) {
  return (editor: LexicalEditor) => registerPopupPlugin(editor, props);
}
