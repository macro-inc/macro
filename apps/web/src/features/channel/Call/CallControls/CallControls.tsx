import { fireAndForget } from '@core/util/fireAndForget';
import { isPlatform } from '@core/util/platform';
import { type Accessor, type JSX, Show } from 'solid-js';
import { useMaybeNativeCallState } from '../native-call-state';
import { setNativeCallKitVideoOverlayMode } from '../use-callkit';
import { CallControlsDefaultAndPanelRow } from './CallControlsDefaultAndPanelRow';

export type CallControlsProps = {
  /** Leave / hang up — parent supplies tab switch, `leaveCall()`, etc. */
  onLeave: () => void | Promise<void>;
  onSettingsOpenChange?: (open: boolean) => void;
  compact?: boolean;
  when?: boolean | Accessor<boolean>;
  /** Controls ahead of the microphone. */
  leading?: JSX.Element;
  children?: JSX.Element;
};

function readWhen(when: boolean | Accessor<boolean> | undefined): boolean {
  if (when === undefined) return true;
  return typeof when === 'function' ? when() : when;
}

/** Mic / camera / screen / leave wired to `useCallContext()`. */
export function CallControls(props: CallControlsProps) {
  const nativeCall = useMaybeNativeCallState();

  return (
    <Show when={readWhen(props.when)}>
      <Show when={isPlatform('android') && nativeCall?.snapshot()}>
        <div class="flex gap-2">
          {props.leading}
          <button
            type="button"
            onClick={() =>
              fireAndForget(
                setNativeCallKitVideoOverlayMode('expanded'),
                'channel-call'
              )
            }
          >
            Open call controls
          </button>
          <button
            type="button"
            onClick={() => fireAndForget(props.onLeave(), 'channel-call')}
          >
            End call
          </button>
          {props.children}
        </div>
      </Show>
      <Show when={!nativeCall?.snapshot()}>
        <CallControlsDefaultAndPanelRow
          compact={props.compact}
          onLeave={props.onLeave}
          onSettingsOpenChange={props.onSettingsOpenChange}
          leading={props.leading}
        >
          {props.children}
        </CallControlsDefaultAndPanelRow>
      </Show>
    </Show>
  );
}
