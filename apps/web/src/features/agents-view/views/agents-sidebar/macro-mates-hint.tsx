import { MacroMatesCard } from '@app/features/channels-view/components/macro-mates-card';
import { MacroMatesInviteRow } from '@app/features/channels-view/components/macro-mates-invite-row';
import { macroMatesRevealRequest } from '@app/features/channels-view/primitives/macro-mates-reveal';
import { useOwnedTeammates } from '@app/features/channels-view/primitives/owned-teammates';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { Show } from 'solid-js';

/**
 * Where the Agents sidebar listed the viewer's agent teammates: a card
 * pointing to Chat's Macro mates section, which lists them now, with the
 * invite `+` the list had; with no Macro mates, only the invite row.
 */
export function MacroMatesHint(props: {
  /** Opens the agent creator. */
  onInvite: () => void;
}) {
  const { enabled, owned, canInvite, listState } = useOwnedTeammates();
  // With no Macro mates there is nothing to point to: only the invite row.
  const noMates = () => listState() === 'ready' && owned().length === 0;
  const layout = useSplitLayout();
  const goToChat = () => {
    macroMatesRevealRequest.request();
    layout.openWithSplit(
      { type: 'component', id: 'channels' },
      {
        resume: true,
        mergeHistory: false,
        allowDuplicate: true,
        referredFrom: 'agents',
      }
    );
  };

  return (
    <Show when={enabled()}>
      <Show
        when={!noMates()}
        fallback={
          <Show when={canInvite()}>
            <MacroMatesInviteRow onInvite={props.onInvite} />
          </Show>
        }
      >
        <Show when={owned().length > 0}>
          <MacroMatesCard
            mates={owned().map((agent) => ({
              userId: agent.userId,
              name: agent.name,
            }))}
            onOpen={goToChat}
            onInvite={canInvite() ? props.onInvite : undefined}
          />
        </Show>
      </Show>
    </Show>
  );
}
