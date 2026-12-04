import type { TemplateContents } from '@app/features/templates/core/contents';
import type { createTaskComposerProperties } from '@block-md/util/taskComposerProperties';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { $removeNodeAndRestoreSelection } from '@core/component/LexicalMarkdown/plugins/shared/removeNodeAndRestoreSelection';
import type { MentionLinkResolver } from '@core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin';
import {
  editorStateAsMarkdown,
  setEditorStateFromMarkdown,
} from '@core/component/LexicalMarkdown/utils';
import { fireAndForget } from '@core/util/fireAndForget';
import { $dfs } from '@lexical/utils';
import { $isImageNode, $isVideoNode } from '@macro-inc/lexical-core';
import type { LexicalEditor } from 'lexical';
import { tabbable } from 'tabbable';

/** Use the editor's canonical Markdown for both the draft and its pristine baseline. */
export function applyTemplateToEditor(
  template: TemplateContents,
  editor: LexicalEditor | undefined
): TemplateContents {
  if (!editor) return template;
  setEditorStateFromMarkdown(editor, template.descriptionMarkdown);
  return { ...template, descriptionMarkdown: editorStateAsMarkdown(editor) };
}

/** Template descriptions reuse rich text but never inherit task attachments. */
export function removeTemplateAttachments(
  editor: LexicalEditor | undefined
): string | undefined {
  if (!editor) return undefined;
  editor.update(
    () => {
      for (const { node } of $dfs()) {
        if ($isImageNode(node) || $isVideoNode(node))
          $removeNodeAndRestoreSelection(node);
      }
    },
    { discrete: true }
  );
  return editorStateAsMarkdown(editor);
}

/** Configure the task body once, independently of template selection and submission. */
export function createTaskBodyEditor(options: {
  resolveAppLink: MentionLinkResolver | undefined;
  tags: ReturnType<typeof createTaskComposerProperties>['composerTags'];
  onChange(markdown: string): void;
  editor(): LexicalEditor | undefined;
  container(): HTMLDivElement | undefined;
}) {
  const leave = (event: KeyboardEvent, direction: -1 | 1) => {
    const root = options.editor()?.getRootElement();
    const container = options.container();
    if (!root || !container) return;
    const elements = tabbable(container);
    const index = elements.indexOf(root);
    const target =
      index >= 0
        ? elements.at((index + direction + elements.length) % elements.length)
        : direction === 1
          ? elements.at(0)
          : elements.at(-1);
    if (!target) return;
    target.focus();
    event.preventDefault();
    event.stopPropagation();
  };
  return buildConfig('markdown')
    .withAppLinkResolver(options.resolveAppLink)
    .withMentions()
    .withTags({
      applyTargetLabel: 'Task',
      isApplied: (tag) => options.tags.isApplied(tag.optionId),
      onCreate: (tag) =>
        fireAndForget(
          options.tags.applyTag(tag.scope, tag.optionId),
          'compose-task'
        ),
    })
    .withEmojis()
    .withActions()
    .withCode({ promptBlocks: true })
    .withMedia({ fileDrop: true })
    .withSelectionData()
    .withFloatingFormatMenu()
    .withHistory()
    .onChange(options.onChange)
    .onFocusLeave({
      onStart: (event) => leave(event, -1),
      onEnd: (event) => leave(event, 1),
    })
    .onEscape(() => {
      options.container()?.focus();
      return true;
    });
}
