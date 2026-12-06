import { openChatWithAgent } from '@app/features/chat/ChatWithAgentButton';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { For, Show } from 'solid-js';
import { DraftOriginBar } from './components/draft-origin-bar';
import { useDraftOrigin } from './queries/draft-origin';
import { createItemOpener, openSuggestion } from './suggestion-actions';
import { SUGGESTION_ITEM_PARTS } from './suggestion-items';

/** What Rewrite types into the agent composer after the thread, for the person to finish. */
const REWRITE_REQUEST =
  'Rewrite my draft reply in this thread, keeping it a draft: ';

/** Hand a reply draft in `thread` to Ask Macro to rewrite, for the person to finish. */
export function rewriteDraftReply(thread: { id: string; name: string }) {
  fireAndForget(
    openChatWithAgent(
      { type: 'email', id: thread.id, name: thread.name },
      REWRITE_REQUEST
    ),
    'suggestions.rewrite_draft'
  );
}

/**
 * The footer for a reply draft a suggestions session wrote, for the thread
 * that shows it. Renders nothing for any other draft, or while suggestions
 * are off.
 */
export function SuggestionDraftOrigin(props: {
  draftId: string;
  thread: { id: string; name: string };
  /** Before the agent composer opens, so the thread follows the session sent from it. */
  onRewrite?: () => void;
}) {
  const origin = useDraftOrigin(() => props.draftId);
  const layout = useSplitLayout();
  const splitPanel = useSplitPanel();
  const openItem = createItemOpener(layout);
  const rewrite = () => {
    props.onRewrite?.();
    rewriteDraftReply(props.thread);
  };

  return (
    <Show when={origin()}>
      {(found) => (
        <DraftOriginBar
          onOpenSuggestion={() =>
            openSuggestion(
              layout,
              found().suggestion,
              globalSplitManager(),
              splitPanel?.handle
            )
          }
          onRewrite={rewrite}
        >
          <For each={found().sources}>
            {(source) => (
              <SUGGESTION_ITEM_PARTS.Source
                target={source}
                onOpen={() => openItem(source)}
              />
            )}
          </For>
        </DraftOriginBar>
      )}
    </Show>
  );
}
