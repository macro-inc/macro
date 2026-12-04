import { portraitOf } from '@macro-inc/agent-portrait';
import { Avatar } from '@ui';
import { Match, Switch } from 'solid-js';
import type { AgentFace } from '../core/character';
import { GeneratedPortrait } from './portrait/generated-portrait';

/**
 * The agent's face as the creator shows it: its generated portrait, or the
 * picture uploaded for it (its initial while that loads or if it breaks).
 * It fills its container, which sets its size.
 */
export function AgentFaceAvatar(props: { face: AgentFace; initial: string }) {
  return (
    <Switch>
      <Match when={props.face.kind === 'portrait' ? props.face : undefined}>
        {(portrait) => (
          <GeneratedPortrait
            portrait={portraitOf(portrait().look)}
            class="size-full shrink-0 rounded-full"
          />
        )}
      </Match>
      <Match when={props.face.kind === 'picture' ? props.face : undefined}>
        {(picture) => (
          <Avatar
            size="fill"
            class="shrink-0 border border-edge bg-surface-2 text-ink"
          >
            <Avatar.Image src={picture().url} alt="" />
            <Avatar.Fallback>{props.initial}</Avatar.Fallback>
          </Avatar>
        )}
      </Match>
    </Switch>
  );
}
