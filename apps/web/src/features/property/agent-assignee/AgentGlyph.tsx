import { BotMarkAvatar } from '@core/component/BotMarkAvatar';
import { firstPartyBotMark } from '@core/component/firstPartyBotMark';
import RobotIcon from '@icon/system/regular/robot.svg';
import { Avatar, cn } from '@ui';
import { Match, Switch } from 'solid-js';

/**
 * An agent's picture: Macro's and partners' own marks, an agent's photo, or
 * else a plain muted robot sized like the icons beside it, with no ring.
 */
export function AgentGlyph(props: {
  id: string;
  photoUrl?: string;
  /** The robot's size, as the neighbouring icons have it. */
  class?: string;
}) {
  return (
    <Switch
      fallback={
        <RobotIcon
          data-slot="agent-glyph"
          aria-hidden="true"
          class={cn('size-4 shrink-0 text-ink-muted', props.class)}
        />
      }
    >
      <Match when={firstPartyBotMark(props.id)} keyed>
        {(mark) => <BotMarkAvatar mark={mark} size="sm" />}
      </Match>
      <Match when={props.photoUrl}>
        {(photoUrl) => (
          <Avatar size="sm">
            <Avatar.Image src={photoUrl()} alt="" />
          </Avatar>
        )}
      </Match>
    </Switch>
  );
}
