import { getSaveState } from '@core/component/LexicalMarkdown/utils';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { downloadFile } from '@filesystem/download';
import { $convertToMarkdownString } from '@lexical/markdown';
import { $dfsIterator } from '@lexical/utils';
import { $isDetailsNode, EXTERNAL_TRANSFORMERS } from '@macro-inc/lexical-core';
import { createCallback } from '@solid-primitives/rootless';
import type { LexicalEditor } from 'lexical';
import { useMarkdownDocument } from '../context/markdown-document-context';

function exportDocumentMarkdown(editor: LexicalEditor): string {
  // The exported copy shows every body while the live document keeps its state.
  const snapshot = editor.parseEditorState(
    editor.getEditorState().toJSON(),
    () => {
      for (const { node } of $dfsIterator()) {
        if ($isDetailsNode(node)) node.setOpen(true);
      }
    }
  );
  return snapshot.read(() => $convertToMarkdownString(EXTERNAL_TRANSFORMERS), {
    editor,
  });
}

export function useDownloadDocumentAsMarkdownText() {
  const { persistedName, fallbackName, state } = useMarkdownDocument();
  const fileName = () => persistedName() || fallbackName();

  return createCallback(() => {
    const editor = state.editor.md.editor;
    if (editor === undefined) return;

    const fileNameWithExtension = `${fileName()}.md`;
    const markdownString = exportDocumentMarkdown(editor);

    const blob = new Blob([markdownString], { type: 'text/markdown' });
    fireAndForget(
      downloadFile(blob, fileNameWithExtension),
      'markdown-download'
    );
  });
}

/** Copies the document as Markdown, with no success toast; failures toast. */
export function useCopyDocumentAsMarkdown() {
  const { state } = useMarkdownDocument();

  return createCallback(async () => {
    const editor = state.editor.md.editor;
    if (!editor) return false;

    try {
      await navigator.clipboard.writeText(exportDocumentMarkdown(editor));
      return true;
    } catch (error) {
      console.error('Failed to copy markdown', error);
      toast.failure('Failed to copy markdown');
      return false;
    }
  });
}

export function useDownloadDocumentAsJson() {
  const { persistedName, fallbackName, state } = useMarkdownDocument();
  const fileName = () => persistedName() || fallbackName();

  return createCallback(() => {
    const editor = state.editor.md.editor;
    if (!editor) {
      return;
    }
    const fileNameWithExtension = `${fileName()}.json`;
    const json = getSaveState(editor.getEditorState());
    const blob = new Blob([JSON.stringify(json, null, 2)], {
      type: 'application/json',
    });
    fireAndForget(
      downloadFile(blob, fileNameWithExtension),
      'markdown-download'
    );
  });
}
