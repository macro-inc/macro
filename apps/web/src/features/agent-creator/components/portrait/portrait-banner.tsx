// From the agents view's New agent dialog (#12978, by Jacob).
import { createUniqueId } from 'solid-js';
import type { AgentPortrait } from '../../core/agent-portrait';
import { PortraitBackgroundShapes } from './portrait-background';

/** An agent's colour and background painted across a wide band. */
export function PortraitBanner(props: {
  portrait: AgentPortrait;
  class?: string;
}) {
  // The gradient is looked up by document-wide id.
  const id = createUniqueId();

  return (
    <svg
      viewBox="0 0 496 120"
      preserveAspectRatio="xMidYMid slice"
      class={props.class}
      aria-hidden="true"
      data-new-agent-banner=""
      data-portrait-palette={props.portrait.palette.name}
      data-portrait-background={props.portrait.background}
    >
      <defs>
        <linearGradient id={`${id}-fill`} x1="0" y1="1" x2="1" y2="0">
          <stop offset="0" stop-color={props.portrait.palette.dark} />
          <stop offset="0.5" stop-color={props.portrait.palette.mid} />
          <stop offset="1" stop-color={props.portrait.palette.light} />
        </linearGradient>
      </defs>
      <rect width="496" height="120" fill={`url(#${id}-fill)`} />
      <PortraitBackgroundShapes
        background={props.portrait.background}
        palette={props.portrait.palette}
        wide
      />
    </svg>
  );
}
