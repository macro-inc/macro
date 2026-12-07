import type { EditorConfigBuilder } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { ComposerEditor } from '@core/component/LexicalMarkdown/component/ComposerEditor';
import { SELECTION_FROM_CODE_COMMAND } from '@core/component/LexicalMarkdown/plugins';
import {
  $createRangeSelection,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $setSelection,
  COMMAND_PRIORITY_LOW,
  type EditorState,
  KEY_ESCAPE_COMMAND,
  type SerializedElementNode,
  type SerializedLexicalNode,
  type SerializedTextNode,
} from 'lexical';
import { createEffect, createSignal, onCleanup, untrack } from 'solid-js';
import type { DraftEdit, InputSession } from '../context/input-session';

function textOf(state: EditorState) {
  return state.read(() => $getRoot().getTextContent());
}

/**
 * The document without its inline formatting, which splits and merges text
 * nodes: two states of the same shape differ only in bold, italic and such,
 * while a link or mention changes it.
 */
function shapeOf(state: EditorState) {
  const shape = (node: SerializedLexicalNode): unknown => {
    if (node.type === 'text') return (node as SerializedTextNode).text;
    const { children, textFormat, textStyle, ...rest } =
      node as SerializedElementNode & {
        textFormat?: unknown;
        textStyle?: unknown;
      };
    if (!children) return rest;
    const merged: unknown[] = [];
    for (const child of children) {
      const value = shape(child);
      const last = merged.length - 1;
      if (typeof value === 'string' && typeof merged[last] === 'string')
        merged[last] += value;
      else merged.push(value);
    }
    return { ...rest, children: merged };
  };
  return JSON.stringify(shape(state.toJSON().root));
}

function selectsAllText(state: EditorState) {
  return state.read(() => {
    const selection = $getSelection();
    if (!$isRangeSelection(selection) || selection.isCollapsed()) return false;
    const text = $getRoot().getTextContent().replace(/\s+/g, '');
    return (
      text.length > 0 && selection.getTextContent().replace(/\s+/g, '') === text
    );
  });
}

/** Keep the Lexical document mounted while inference reveals editable fields. */
export function DraftEditor(props: {
  config: EditorConfigBuilder;
  text: string;
  disabled: boolean;
  onChange: (markdown: string, edit: DraftEdit) => void;
  onSubmit: () => void;
  initialSelection?: { start: number; end: number };
  registerFocus?: (focus: () => void) => void;
  registerEscape?: InputSession['registerEscape'];
}) {
  const [connected, setConnected] = createSignal(false);
  const initialValue = untrack(() => props.text);
  // Lexical's update listeners can run before or after onChange for the same
  // edit, so keep the last commit's states and read the one before the edit.
  let commit: { before: EditorState; after: EditorState } | undefined;
  let reportedComposing = false;
  let stopTracking: (() => void) | undefined;
  let stopEscape: (() => void) | undefined;
  onCleanup(() => {
    stopTracking?.();
    stopEscape?.();
    props.registerEscape?.(undefined);
  });
  const config = props.config
    .onChange((markdown) => {
      if (markdown === props.text) return;
      const editor = config.controls.getLexical();
      const now = editor.getEditorState();
      const before =
        commit?.after === now ? commit.before : (commit?.after ?? now);
      // Formatting changes the Markdown, not the text.
      const textChanged = textOf(before) !== textOf(now);
      const replacedAll = textChanged && selectsAllText(before);
      const sameWords =
        !!commit && !textChanged && shapeOf(before) === shapeOf(now);
      reportedComposing = editor.isComposing();
      props.onChange(markdown, {
        replacedAll,
        sameWords,
        composing: reportedComposing,
      });
    })
    .onEnter((event) => {
      if (
        !(event.metaKey || event.ctrlKey) ||
        event.isComposing ||
        config.controls.isInlineMenuOpen()
      )
        return false;
      props.onSubmit();
      return true;
    });

  // External draft restoration and successful submission update the editor.
  // Ordinary typing must keep Lexical's selection, formatting and undo history.
  createEffect(() => {
    if (!connected()) return;
    const text = props.text;
    untrack(() => {
      // Replacing the document under an input method's composition breaks it.
      if (config.controls.getLexical().isComposing()) return;
      if (text !== config.controls.getMarkdown())
        config.controls.setMarkdown(text);
    });
  });

  return (
    <div class="relative flex min-w-0 flex-1 flex-col justify-center">
      <ComposerEditor
        config={config}
        placeholder="Your input"
        initialValue={initialValue}
        disabled={props.disabled}
        portalScope="local"
        linkMenuPortalScope="local"
        class="h-auto! [&>[data-markdown-editable]]:max-h-80! [&>[data-markdown-editable]]:outline-none [&>[data-markdown-placeholder]]:hidden min-h-0! py-0.5 text-[length:inherit]! leading-[inherit]! [&>[data-markdown-editable]]:min-h-0! [&>[data-markdown-editable]]:text-ink-muted [&>[data-markdown-editable]]:leading-[inherit]!"
        refFn={(element) => {
          element.setAttribute('aria-label', 'Your input');
          element.setAttribute('data-universal-input', '');
        }}
        onConnect={() => {
          setConnected(true);
          props.registerFocus?.(() => config.controls.focus());
          const editor = config.controls.getLexical();
          if (props.registerEscape) {
            // The editor's open menus take Escape at a higher priority, so
            // the host's Escape reaching this listener closed none. It stops
            // here rather than going on to blur the editor, as Lexical would.
            let offered: KeyboardEvent | undefined;
            let unclaimed = false;
            stopEscape = editor.registerCommand(
              KEY_ESCAPE_COMMAND,
              (event) => {
                if (!event || event !== offered) return false;
                unclaimed = true;
                return true;
              },
              COMMAND_PRIORITY_LOW
            );
            props.registerEscape((event) => {
              offered = event;
              unclaimed = false;
              editor.dispatchCommand(KEY_ESCAPE_COMMAND, event);
              offered = undefined;
              return !unclaimed;
            });
          }
          stopTracking = editor.registerUpdateListener(
            ({ editorState, prevEditorState }) => {
              commit = { before: prevEditorState, after: editorState };
              // A composition can end without changing the text, as when it
              // is cancelled over its placeholder: report its end all the same.
              if (reportedComposing && !editor.isComposing()) {
                reportedComposing = false;
                props.onChange(config.controls.getMarkdown(), {
                  replacedAll: false,
                  sameWords: false,
                  composing: false,
                });
              }
            }
          );
          const selection = props.initialSelection;
          if (selection) {
            editor.update(
              () => {
                const nodes = $getRoot().getAllTextNodes();
                if (!nodes.length) return;
                editor.dispatchCommand(SELECTION_FROM_CODE_COMMAND, undefined);
                const range = $createRangeSelection();
                const pointAt = (offset: number) => {
                  for (const node of nodes) {
                    const length = node.getTextContentSize();
                    if (offset <= length) return { node, offset };
                    offset -= length;
                  }
                  const node = nodes[nodes.length - 1];
                  return { node, offset: node.getTextContentSize() };
                };
                const anchor = pointAt(selection.start);
                const focus = pointAt(selection.end);
                range.anchor.set(anchor.node.getKey(), anchor.offset, 'text');
                range.focus.set(focus.node.getKey(), focus.offset, 'text');
                $setSelection(range);
              },
              { discrete: true }
            );
            editor.getRootElement()?.focus();
          }
        }}
      />
    </div>
  );
}
