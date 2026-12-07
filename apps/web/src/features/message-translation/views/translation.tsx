import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { TranslationButton } from '../components/translation-button';
import type { TranslationHandle } from '../core/translation';

export function TranslationControl(props: {
  translation?: TranslationHandle;
  surface: 'channel' | 'email';
  controlMount?: Accessor<HTMLElement | undefined>;
}) {
  const control = (
    <Show when={props.translation?.visible()}>
      <TranslationButton
        pending={props.translation?.pending() ?? false}
        translated={props.translation?.translated() ?? false}
        surface={props.surface}
        onClick={(event) =>
          fireAndForget(props.translation?.toggle(event), 'message.translate')
        }
      />
    </Show>
  );
  return (
    <Show when={props.controlMount} fallback={control}>
      {(mount) => (
        <Show when={mount()()}>
          {(element) => <Portal mount={element()}>{control}</Portal>}
        </Show>
      )}
    </Show>
  );
}
