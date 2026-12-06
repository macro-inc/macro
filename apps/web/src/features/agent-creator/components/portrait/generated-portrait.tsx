// From the agents view's New agent dialog (#12978, by Jacob).
import {
  type AgentPortrait,
  portraitFaceMarkup,
} from '@macro-inc/agent-portrait';
import { createUniqueId } from 'solid-js';

/**
 * The picture of an agent that has none of its own: a soft two-tone gradient
 * with a pair of eyes, drawn by the shared portrait markup, so it is the face
 * the stored picture and the agent itself draw.
 */
export function GeneratedPortrait(props: {
  portrait: AgentPortrait;
  class?: string;
}) {
  // Gradients and filters are looked up by document-wide id.
  const id = createUniqueId();
  const portrait = () => props.portrait;

  return (
    <svg
      viewBox="0 0 40 40"
      class={props.class}
      aria-hidden="true"
      data-portrait-palette={portrait().palette.name}
      data-portrait-background={portrait().background}
      data-portrait-eye-tilt={portrait().eyeTilt}
      innerHTML={portraitFaceMarkup(portrait(), id)}
    />
  );
}
