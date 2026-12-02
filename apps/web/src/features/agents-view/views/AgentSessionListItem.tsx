import { openExternalUrl } from '@core/util/url';
import type { AgentSessionEntity } from '@entity';
import RoutineIcon from '@icon/system/regular/clock-clockwise.svg';
import { children, type JSX, Show } from 'solid-js';
import { AgentSessionCodeLink } from '../components/AgentSessionCodeLink';
import { AgentSessionRow } from '../components/AgentSessionRow';
import { SessionStatusGlyph } from '../components/session-status-glyph/session-status-glyph';
import { kindForHarness, modeForKind, systemBotKind } from '../core/agent-kind';
import { conversationState } from '../core/conversation-state';
import { compactAge } from '../core/format-age';
import type { AgentsMode } from '../core/mode';
import { conversationTimestamp } from '../core/recent-conversations';
import { sessionRowStatus } from '../core/session-status';
import { conversationCodeDetails } from '../queries/conversation-code-details';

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

/**
 * One line, as in the Agents list: the status glyph says whether the session
 * is working, waiting on you, failed or unread. Persisted list metadata stays
 * fresh through the session update events.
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
  const hoverAction = children(() => props.hoverAction);
  const details = () =>
    mode() === 'code' ? conversationCodeDetails(props.entity) : undefined;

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
        <SessionStatusGlyph
          state={sessionRowStatus(state(), failed(), !!props.unread, false)}
        />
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
            {(details) => (
              <AgentSessionCodeLink
                details={details()}
                onOpenPullRequest={() => {
                  // PRs open on GitHub for now, not in the PR split.
                  const url = details().pullRequest?.url;
                  if (url) openExternalUrl(url);
                }}
              />
            )}
          </Show>
        </>
      }
    />
  );
}
