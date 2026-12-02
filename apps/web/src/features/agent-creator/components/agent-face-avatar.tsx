import { Avatar, type AvatarSize } from '@ui';
import { Show } from 'solid-js';
import { type AgentFace, agentFacePath } from '../core/character';

/** The agent's face as the creator shows it: a preset picture, or its initial. */
export function AgentFaceAvatar(props: {
  face: AgentFace;
  initial: string;
  size: AvatarSize;
}) {
  return (
    <Avatar
      size={props.size}
      class="shrink-0 border border-edge bg-surface-2 text-ink"
    >
      <Show when={props.face.kind === 'preset' ? props.face : undefined}>
        {(preset) => (
          <Avatar.Image src={agentFacePath(preset().preset)} alt="" />
        )}
      </Show>
      <Avatar.Fallback>{props.initial}</Avatar.Fallback>
    </Avatar>
  );
}
