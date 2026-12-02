import { agentSessionMark } from '@core/component/agentSessionMark';
import { openExternalUrl } from '@core/util/url';
import type { AgentSessionEntity } from '@entity';
import RoutineIcon from '@icon/system/regular/clock-clockwise.svg';
import { children, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { AgentSessionRow } from '../components/AgentSessionRow';
import { SessionStatusGlyph } from '../components/session-status-glyph/session-status-glyph';
import { kindForHarness, modeForKind, systemBotKind } from '../core/agent-kind';
import { conversationState } from '../core/conversation-state';
import { compactAge } from '../core/format-age';
import type { AgentsMode } from '../core/mode';
import { conversationTimestamp } from '../core/recent-conversations';
import { sessionRowStatus } from '../core/session-status';
import { conversationCodeDetails } from '../queries/conversation-code-details';
import { ConversationCodeLink } from './shared/conversation-code-link/conversation-code-link';
import { copyBranchName } from './shared/conversation-code-link/copy-branch-name';

type Props = {
  entity: AgentSessionEntity;
  /** The row button's id, for a list that points at its focused row. */
  domId?: string;
  active?: boolean;
  focused?: boolean;
  unread?: boolean;
  mode?: AgentsMode;
  onOpen?: (event: MouseEvent) => void;
  /** Shown at the row's end on hover, as a notification's Mark done. */
  hoverAction?: JSX.Element;
};

// PRs open on GitHub from these rows, not in the PR split.
const CODE_ACTIONS = {
  openPullRequest: (pr: { url: string }) => openExternalUrl(pr.url),
  openBranch: openExternalUrl,
  copyBranch: copyBranchName,
};

/**
 * One line, as in the Agents list. While a session works, waits on you or
 * has failed, its status glyph leads; once it is done, the mark of the agent
 * that ran it (Claude, Codex, Cursor, Macro) does, and unread is the trailing
 * dot other Home rows use. Persisted list metadata stays fresh through the
 * session update events.
 */
export function AgentSessionListItem(props: Props) {
  const mode = () =>
    props.entity.harness
      ? modeForKind(kindForHarness(props.entity.harness))
      : (props.mode ??
        modeForKind(systemBotKind(props.entity.botId) ?? 'agent'));
  const state = () =>
    conversationState(props.entity.status, props.entity.turnState);
  const failed = () => props.entity.turnState === 'failed';
  const status = () => sessionRowStatus(state(), failed(), false, false);
  const mark = () => agentSessionMark(props.entity);
  const hoverAction = children(() => props.hoverAction);
  const details = () => {
    if (mode() !== 'code') return undefined;
    const code = conversationCodeDetails(props.entity);
    return code?.pullRequest || code?.branch ? code : undefined;
  };

  return (
    <AgentSessionRow
      id={props.entity.id}
      domId={props.domId}
      title={props.entity.name || 'Untitled conversation'}
      kind={mode()}
      state={state()}
      failed={failed()}
      active={props.active}
      focused={props.focused}
      unread={props.unread}
      onOpen={props.onOpen}
      hoverAction={hoverAction()}
      timestamp={compactAge(conversationTimestamp(props.entity))}
      leading={
        <Show
          when={status() !== 'idle'}
          fallback={
            <Dynamic
              component={mark().Icon}
              data-agent-session-mark
              aria-hidden="true"
              class={`size-4 ${mark().class}`}
            />
          }
        >
          <SessionStatusGlyph state={status()} />
        </Show>
      }
      trailing={
        <>
          <Show when={props.entity.source === 'routine'}>
            <RoutineIcon
              aria-hidden={false}
              aria-label="Routine run"
              class="pointer-events-none relative size-3.5 shrink-0 text-ink-extra-muted"
            />
          </Show>
          <Show when={details()}>
            {(code) => (
              <span class="pointer-events-auto relative flex size-4 shrink-0 items-center justify-center">
                <ConversationCodeLink
                  details={code()}
                  actions={CODE_ACTIONS}
                  onOpenRow={props.onOpen}
                />
              </span>
            )}
          </Show>
          <Show when={props.unread}>
            <span
              aria-label="Unread"
              class="pointer-events-none relative size-1.5 shrink-0 rounded-full bg-accent"
              classList={{
                'group-hover/agent-session:hidden': Boolean(hoverAction()),
              }}
            />
          </Show>
        </>
      }
    />
  );
}
