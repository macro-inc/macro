import { UserIcon, type UserIconSize } from '@core/component/UserIcon';
import RobotIcon from '@icon/system/regular/robot.svg';
import { cn } from '@ui';
import { Show } from 'solid-js';
import { usePropertyUserDisplay } from '../hooks/usePropertyUserDisplay';
import { drawsAgentGlyph } from './agent-field';

type AgentGlyphProps = {
  id: string;
  /** A person's already-resolved name, as `UserIcon` takes it. */
  name?: string;
  /** The avatar's size for a person, a pictured agent or a brand mark. */
  size?: UserIconSize;
  class?: string;
};

/**
 * A principal's mark on agent surfaces (the Agent pill and row, Agent cells
 * and groups, agent filters), with the agent's picture from its profile: an
 * agent with no picture is the robot glyph itself, drawn like the row's other
 * property icons rather than as an avatar circle that reads as a status dot.
 * People, pictured agents and first-party bots keep their avatar.
 */
export function AgentGlyph(props: AgentGlyphProps) {
  const display = usePropertyUserDisplay(() => props.id);
  return <AgentGlyphView {...props} photoUrl={display.photoUrl()} />;
}

/** `AgentGlyph` for a caller that already has the picture, such as a menu row. */
export function AgentGlyphView(
  props: AgentGlyphProps & { photoUrl: string | undefined }
) {
  return (
    <Show
      when={drawsAgentGlyph(props.id, props.photoUrl)}
      fallback={
        <UserIcon
          id={props.id}
          name={props.name}
          size={props.size ?? 'sm'}
          photoUrl={props.photoUrl}
          suppressClick
          showTooltip={false}
          class={props.class}
        />
      }
    >
      <RobotIcon
        aria-hidden="true"
        class={cn('size-3.5 shrink-0 text-ink-muted', props.class)}
      />
    </Show>
  );
}
