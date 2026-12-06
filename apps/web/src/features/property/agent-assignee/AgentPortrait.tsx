import { BotMarkAvatar } from '@core/component/BotMarkAvatar';
import { UserIcon, type UserIconProps } from '@core/component/UserIcon';
import { Avatar, type AvatarSize } from '@ui';
import { createMemo, Show } from 'solid-js';
import { usePropertyUserDisplay } from '../hooks/usePropertyUserDisplay';
import { isAgentAssigneeId } from './agent-assignee';
import { agentPicture } from './agent-picture';

/**
 * An agent's avatar, sized and styled as a person's: Macro's or a partner's
 * mark, its photo, or its initial where a person without a photo shows
 * theirs (see `agentPicture`).
 */
export function AgentPortrait(props: {
  id: string;
  name: string;
  photoUrl?: string;
  size?: AvatarSize;
  class?: string;
}) {
  const size = () => props.size ?? 'sm';
  const picture = createMemo(() =>
    agentPicture({ id: props.id, name: props.name, photoUrl: props.photoUrl })
  );
  const mark = () => {
    const shown = picture();
    return shown.kind === 'mark' ? shown.mark : undefined;
  };
  const photoUrl = () => {
    const shown = picture();
    return shown.kind === 'photo' ? shown.url : undefined;
  };
  const initial = () => {
    const shown = picture();
    return shown.kind === 'mark' ? undefined : shown.initial;
  };
  return (
    <Show
      when={mark()}
      keyed
      fallback={
        <Avatar data-slot="agent-avatar" size={size()} class={props.class}>
          <Show when={photoUrl()}>
            {(url) => <Avatar.Image class="bg-surface" src={url()} alt="" />}
          </Show>
          <Avatar.Fallback class="font-semibold">{initial()}</Avatar.Fallback>
        </Avatar>
      }
    >
      {(shownMark) => (
        <BotMarkAvatar mark={shownMark} size={size()} class={props.class} />
      )}
    </Show>
  );
}

/** An agent's avatar found by its id: its name and photo from its profile. */
function AgentPortraitById(props: {
  id: string;
  photoUrl?: string;
  size?: AvatarSize;
  class?: string;
}) {
  const display = usePropertyUserDisplay(() => props.id);
  return (
    <AgentPortrait
      id={props.id}
      name={display.name()}
      photoUrl={props.photoUrl ?? display.photoUrl()}
      size={props.size}
      class={props.class}
    />
  );
}

/**
 * An assignee's avatar: a person's `UserIcon`, or an agent's portrait, so an
 * agent among the assignees shows its photo or initial, never a stock icon.
 */
export function AssigneeAvatar(props: UserIconProps & { id: string }) {
  return (
    <Show when={isAgentAssigneeId(props.id)} fallback={<UserIcon {...props} />}>
      <AgentPortraitById
        id={props.id}
        photoUrl={props.photoUrl}
        size={props.size}
        class={props.class}
      />
    </Show>
  );
}
