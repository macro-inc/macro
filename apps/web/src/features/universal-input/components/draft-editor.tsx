import type { EditorConfigBuilder } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { ComposerEditor } from '@core/component/LexicalMarkdown/component/ComposerEditor';
import {
  $createRangeSelection,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $setSelection,
  type EditorState,
} from 'lexical';
import { createEffect, createSignal, onCleanup, untrack } from 'solid-js';
import type { UniversalInputController } from '../primitives/universal-input';

export type DraftEdit = {
  /** The edit replaced a selection that held all of the text. */
  replacedAll: boolean;
  /** An input method is still composing, so the text can be its placeholder. */
  composing: boolean;
};

/** Applies a DraftEditor's changes to the draft, then tells the host. */
export function followDraftEdits(
  controller: Pick<UniversalInputController, 'draft' | 'sending' | 'setText'>,
  options: {
    /** The draft was given back with its text selected. */
    restored: boolean;
    onTextChange?: (text: string, edit: { composing: boolean }) => void;
  }
) {
  // A restored draft starts over when its first edit replaces all of its
  // text; any other edit keeps its type and fields.
  let restored = options.restored;
  return (text: string, edit: DraftEdit) => {
    if (controller.sending()) return;
    if (restored) {
      if (edit.replacedAll) controller.setText('');
      restored = false;
    }
    // A composition's end is reported even when it left the text as it was,
    // and setting the same text would start inference over.
    if (text !== controller.draft().text) controller.setText(text);
    options.onTextChange?.(text, { composing: edit.composing });
  };
}

function textOf(state: EditorState) {
  return state.read(() => $getRoot().getTextContent());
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
}) {
  const [connected, setConnected] = createSignal(false);
  const initialValue = untrack(() => props.text);
  // Lexical's update listeners can run before or after onChange for the same
  // edit, so keep the last commit's states and read the one before the edit.
  let commit: { before: EditorState; after: EditorState } | undefined;
  let reportedComposing = false;
  let stopTracking: (() => void) | undefined;
  onCleanup(() => stopTracking?.());
  const config = props.config
    .onChange((markdown) => {
      if (markdown === props.text) return;
      const editor = config.controls.getLexical();
      const now = editor.getEditorState();
      const before =
        commit?.after === now ? commit.before : (commit?.after ?? now);
      // Formatting all of the selected text changes the Markdown, not the text.
      const replacedAll =
        textOf(before) !== textOf(now) && selectsAllText(before);
      reportedComposing = editor.isComposing();
      props.onChange(markdown, { replacedAll, composing: reportedComposing });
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
        class="h-auto! [&>[data-markdown-editable]]:max-h-80! [&>[data-markdown-editable]]:outline-none [&>[data-markdown-placeholder]]:hidden min-h-0! py-0.5 text-[length:inherit]! leading-[inherit]! [&>[data-markdown-editable]]:min-h-0! [&>[data-markdown-editable]]:text-ink-muted [&>[data-markdown-editable]]:leading-[inherit]!"
        refFn={(element) => {
          element.setAttribute('aria-label', 'Your input');
          element.setAttribute('data-universal-input', '');
        }}
        onConnect={() => {
          setConnected(true);
          props.registerFocus?.(() => config.controls.focus());
          const editor = config.controls.getLexical();
          stopTracking = editor.registerUpdateListener(
            ({ editorState, prevEditorState }) => {
              commit = { before: prevEditorState, after: editorState };
              // A composition can end without changing the text, as when it
              // is cancelled over its placeholder: report its end all the same.
              if (reportedComposing && !editor.isComposing()) {
                reportedComposing = false;
                props.onChange(config.controls.getMarkdown(), {
                  replacedAll: false,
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
