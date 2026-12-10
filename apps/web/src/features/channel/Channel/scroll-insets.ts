import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { mobilePromptReach } from '@core/component/Toast/mobile-prompt-reach';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';

export type ChannelScrollInsetsOptions = {
  touch?: () => boolean;
  topInset?: () => number;
  hostHeight?: () => number;
  promptReach?: () => number;
  keyboardVisible?: () => boolean;
  inCallPanel?: boolean;
};

/**
 * Full-frame mobile/tablet: the thread list spans the whole screen and
 * messages scroll behind the floating header islands (top) and the floating
 * input + dock (bottom). While a phone prompt shows above the dock, the list
 * ends 1rem above the prompt instead, so its last messages can scroll out
 * from under it. A call's panel is a sheet that covers the prompt, and the
 * virtual keyboard covers the fixed prompt stack too, so neither reserves
 * room for it.
 */
export function channelScrollInsets(options: ChannelScrollInsetsOptions = {}) {
  const touch = options.touch ?? isTouchDevice;
  if (!touch()) return { start: 0, end: 0 };

  const hostHeight = (options.hostHeight ?? FloatRegions.hostHeight)();
  const keyboardVisible = (options.keyboardVisible ?? virtualKeyboardVisible)();
  const promptReach =
    options.inCallPanel || keyboardVisible
      ? 0
      : (options.promptReach ?? mobilePromptReach)();

  return {
    start: options.topInset?.() ?? 0,
    end:
      promptReach > 0
        ? hostHeight + promptReach + 16
        : // '4' here is a magic offset so that the ThreadRail correctly hits the curved edge of the floating input. Not ideal, but low impact and it works.
          hostHeight - 4,
  };
}
