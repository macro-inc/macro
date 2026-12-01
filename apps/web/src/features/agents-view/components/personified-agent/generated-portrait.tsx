import { createUniqueId } from 'solid-js';
import { agentPortrait } from '../../core/agent-portrait';

const EYE_COLOR = '#0E1116';

/**
 * The picture of an agent that has none of its own: a soft two-tone gradient
 * with a pair of eyes, always the same for one agent id.
 */
export function GeneratedPortrait(props: { agentId: string; class?: string }) {
  // Gradients and filters are looked up by document-wide id.
  const id = createUniqueId();
  const portrait = () => agentPortrait(props.agentId);

  return (
    <svg
      viewBox="0 0 40 40"
      class={props.class}
      aria-hidden="true"
      data-portrait-palette={portrait().palette.name}
      data-portrait-eye-tilt={portrait().eyeTilt}
    >
      <defs>
        <clipPath id={`${id}-clip`}>
          <circle cx="20" cy="20" r="20" />
        </clipPath>
        <linearGradient id={`${id}-fill`} x1="0" y1="1" x2="1" y2="0">
          <stop offset="0" stop-color={portrait().palette.dark} />
          <stop offset="0.5" stop-color={portrait().palette.mid} />
          <stop offset="1" stop-color={portrait().palette.light} />
        </linearGradient>
        <radialGradient id={`${id}-rim`} cx="0.5" cy="0.5" r="0.5">
          <stop offset="0.7" stop-color="#000" stop-opacity="0" />
          <stop offset="1" stop-color="#000" stop-opacity="0.2" />
        </radialGradient>
        <filter id={`${id}-glow`} x="-50%" y="-100%" width="200%" height="300%">
          <feGaussianBlur stdDeviation="3.2" />
        </filter>
      </defs>
      <g clip-path={`url(#${id}-clip)`}>
        <rect width="40" height="40" fill={`url(#${id}-fill)`} />
        <path
          d="M-2 15C5 9 13 12 17 20s3 17-3 24H-2z"
          fill={portrait().palette.darkShape}
          opacity="0.6"
        />
        <path
          d="M13-2c5 5 10 11 19 10 5-.5 10-3 10-3V-2z"
          fill={portrait().palette.lightShape}
          opacity="0.5"
        />
        <ellipse
          cx="19"
          cy="8"
          rx="12"
          ry="6"
          fill="#fff"
          opacity="0.2"
          filter={`url(#${id}-glow)`}
        />
        <rect width="40" height="40" fill={`url(#${id}-rim)`} />
        <rect
          x="13"
          y="15.5"
          width="4"
          height="7"
          rx="2"
          fill={EYE_COLOR}
          transform={`rotate(${portrait().eyeTilt} 15 19)`}
        />
        <rect
          x="23"
          y="15.5"
          width="4"
          height="7"
          rx="2"
          fill={EYE_COLOR}
          transform={`rotate(${portrait().eyeTilt} 25 19)`}
        />
      </g>
    </svg>
  );
}
