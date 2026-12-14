import { MacroMatesCard } from '@app/features/channels-view/components/macro-mates-card';
import { macroMatesRevealRequest } from '@app/features/channels-view/primitives/macro-mates-reveal';
import { useOwnedTeammates } from '@app/features/channels-view/primitives/owned-teammates';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { Show } from 'solid-js';

/**
 * Where the Agents sidebar listed the viewer's agent teammates: a card
 * pointing to Chat's Macro mates section, which lists them now, with the
 * invite `+` the list had.
 */
export function MacroMatesHint(props: {
  /** Opens the agent creator. */
  onInvite: () => void;
}) {
  const { enabled, owned, canInvite } = useOwnedTeammates();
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
      <MacroMatesCard
        mates={owned().map((agent) => ({
          userId: agent.userId,
          name: agent.name,
        }))}
        onOpen={goToChat}
        onInvite={canInvite() ? props.onInvite : undefined}
      />
    </Show>
  );
}
