import {
  StaticMarkdown,
  StaticMarkdownContext,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { normalizeGithubMarkdown } from '@macro-inc/lexical-core';
import type { GithubPullRequestWithDetails } from '@service-storage/generated/schemas';
import type { LexicalEditor } from 'lexical';
import { createMemo, onCleanup, Show } from 'solid-js';
import { githubImagesPlugin } from '../util/githubImagesPlugin';

/** The PR description, rendered from its GitHub Markdown. */
export function PrDescription(props: {
  pullRequest?: GithubPullRequestWithDetails;
}) {
  const description = createMemo(() => {
    const raw = props.pullRequest?.description;
    if (!raw) return null;
    const cleaned = normalizeGithubMarkdown(raw);
    return cleaned || null;
  });

  // Images GitHub draws where our importer reads links (a screenshot table).
  const githubImages = githubImagesPlugin(() => props.pullRequest?.description);
  let pluginEditor: LexicalEditor | undefined;
  let unregisterPlugin: (() => void) | undefined;
  const registerPlugin = (editor: LexicalEditor) => {
    if (editor === pluginEditor) return;
    unregisterPlugin?.();
    pluginEditor = editor;
    unregisterPlugin = githubImages(editor);
  };
  onCleanup(() => unregisterPlugin?.());

  return (
    <Show when={description()}>
      {(markdown) => (
        <StaticMarkdownContext>
          <div class="ph-no-capture text-sm wrap-break-word max-w-full overflow-x-auto">
            <StaticMarkdown
              markdown={markdown()}
              target="internal"
              setEditorRef={registerPlugin}
            />
          </div>
        </StaticMarkdownContext>
      )}
    </Show>
  );
}
