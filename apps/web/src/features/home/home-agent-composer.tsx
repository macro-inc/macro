import { startPendingSession } from '@app/features/block-agent/context/pending-session';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { useWarmAgentSessionQuery } from '@queries/agent-session/warm';
import { createEffect } from 'solid-js';
import '../agents-view/agents-view.css';
import {
  createPersistedComposerDraft,
  HOME_CONVERSATION_ATTACHMENTS_KEY,
  HOME_CONVERSATION_DRAFT_KEY,
} from '../agents-view/primitives/composer-draft';
import { createAgentRosterSource } from '../agents-view/queries/agent-roster-source';
import {
  NewChatPage,
  type StartConversation,
} from '../agents-view/views/NewChatPage';
import { registerHomeComposerEnter } from './home-composer-enter';
import { useHomeView } from './home-view-context';

/** Home supplies its saved draft and detail pane to the same composer used by Agents. */
export function HomeAgentComposer(props: { autoFocus?: boolean }) {
  const panel = useSplitPanelOrThrow();
  const home = useHomeView();
  const roster = createAgentRosterSource();
  const settings = useSettingsState();
  const userId = useUserId();
  useWarmAgentSessionQuery(userId);
  const { draft, setDraft } = createPersistedComposerDraft(
    HOME_CONVERSATION_DRAFT_KEY,
    userId
  );
  let focus: (() => void) | undefined;
  let appliedNewChatFocus = 0;
  const applyNewChatFocus = () => {
    // Read the request first so the effect tracks it before focus registers.
    const request = home.newChatFocusRequest();
    if (!focus || request === 0 || request === appliedNewChatFocus) return;
    appliedNewChatFocus = request;
    focus();
  };
  registerHomeComposerEnter(panel.splitHotkeyScope, () => focus?.());
  createEffect(applyNewChatFocus);
  // The session opens in Home's detail pane rather than Agents; the server
  // lists its row as the viewer's work before the sandbox boots.
  const start = (conversation: StartConversation) => {
    const id = startPendingSession({
      ...conversation,
      userId: userId(),
      submitSurface: 'home',
    });
    home.openStartedSession(id);
  };
  return (
    <div class="agents-view-portal agents-scope min-w-0 [&_.newchat]:p-0">
      <NewChatPage
        homeLayout
        roster={roster.roster()}
        rosterLoading={roster.loading()}
        availabilityLoading={roster.availabilityLoading()}
        draft={draft()}
        attachmentsKey={HOME_CONVERSATION_ATTACHMENTS_KEY}
        onDraftChange={setDraft}
        autoFocus={props.autoFocus}
        registerFocus={(callback) => {
          focus = callback;
          applyNewChatFocus();
        }}
        onStart={start}
        onOpenRoster={() => settings.openSettings('Agents')}
      />
    </div>
  );
}
