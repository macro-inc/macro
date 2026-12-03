// From the agents view's New agent dialog (#12978, by Jacob).
import { Match, Switch } from 'solid-js';
import type {
  PortraitBackground,
  PortraitPalette,
} from '../../core/agent-portrait';

/**
 * The soft shapes over a portrait's gradient, drawn for the round face
 * (a 40 by 40 box) or `wide` for the banner (496 by 120).
 */
export function PortraitBackgroundShapes(props: {
  background: PortraitBackground;
  palette: PortraitPalette;
  wide?: boolean;
}) {
  const dark = () => props.palette.darkShape;
  const light = () => props.palette.lightShape;

  return (
    <Switch>
      <Match when={props.background === 'dunes' && props.wide}>
        <path
          d="M0 25c100-30 190 20 280 0s130-20 216-10V0H0z"
          fill={light()}
          opacity="0.3"
        />
        <path
          d="M0 70c80-30 150 20 250-5s160-35 246-10V120H0z"
          fill={dark()}
          opacity="0.45"
        />
        <path
          d="M0 95c90-25 170 20 260 0s150-25 236-5V120H0z"
          fill={dark()}
          opacity="0.6"
        />
      </Match>
      <Match when={props.background === 'dunes'}>
        <path
          d="M-2 10c10-6 18 4 26 0s10-4 18-2V-2H-2z"
          fill={light()}
          opacity="0.35"
        />
        <path
          d="M-2 23c8-5 14 3 22-1s14-6 22-2V44H-2z"
          fill={dark()}
          opacity="0.45"
        />
        <path
          d="M-2 31c9-4 15 4 23 0s13-5 21-1V44H-2z"
          fill={dark()}
          opacity="0.6"
        />
      </Match>
      <Match when={props.background === 'orbit' && props.wide}>
        <circle cx="60" cy="130" r="170" fill={light()} opacity="0.18" />
        <circle cx="60" cy="130" r="110" fill={dark()} opacity="0.3" />
        <circle cx="60" cy="130" r="60" fill={dark()} opacity="0.55" />
      </Match>
      <Match when={props.background === 'orbit'}>
        <circle cx="6" cy="36" r="34" fill={light()} opacity="0.18" />
        <circle cx="6" cy="36" r="24" fill={dark()} opacity="0.3" />
        <circle cx="6" cy="36" r="14" fill={dark()} opacity="0.55" />
      </Match>
      <Match when={props.wide}>
        <path
          d="M-10 50C60 10 150 40 190 80s40 60-20 60H-10z"
          fill={dark()}
          opacity="0.6"
        />
        <path
          d="M250-10c40 40 110 70 190 50 40-10 70-30 70-30V-10z"
          fill={light()}
          opacity="0.45"
        />
      </Match>
      <Match when={true}>
        <path
          d="M-2 15C5 9 13 12 17 20s3 17-3 24H-2z"
          fill={dark()}
          opacity="0.6"
        />
        <path
          d="M13-2c5 5 10 11 19 10 5-.5 10-3 10-3V-2z"
          fill={light()}
          opacity="0.5"
        />
      </Match>
    </Switch>
  );
}
