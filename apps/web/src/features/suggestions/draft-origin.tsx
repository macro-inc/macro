import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { Show } from 'solid-js';
import { DraftOriginBar } from './components/draft-origin-bar';
import { useDraftOrigin } from './queries/draft-origin';
import { openSuggestion } from './suggestion-actions';

/**
 * The footer for a reply draft a suggestions session wrote, for the thread
 * that shows it. Renders nothing for any other draft, or while suggestions
 * are off.
 */
export function SuggestionDraftOrigin(props: {
  draftId: string;
  /** Open the thread composer’s inline rewrite input. */
  onRewrite?: () => void;
  rewriteDisabled?: boolean;
}) {
  const origin = useDraftOrigin(() => props.draftId);
  const layout = useSplitLayout();
  const splitPanel = useSplitPanel();
  const rewrite = () => {
    props.onRewrite?.();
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
          rewriteDisabled={props.rewriteDisabled}
        />
      )}
    </Show>
  );
}
