import { fireAndForget } from '@core/util/fireAndForget';
import { type JSX, Show } from 'solid-js';
import { TranslationButton } from '../components/translation-button';
import type { Translation } from '../core/translation';

/** The button, with what it sits beside in a channel row (a timestamp). */
export function TranslationControl(props: {
  translation: Translation;
  surface: 'channel' | 'email';
  children?: JSX.Element;
}) {
  const button = (
    <TranslationButton
      pending={props.translation.pending()}
      translated={props.translation.translated()}
      surface={props.surface}
      onClick={(event) =>
        fireAndForget(props.translation.toggle(event), 'message.translate')
      }
    />
  );
  return (
    <Show when={props.surface === 'channel'} fallback={button}>
      <span class="inline-flex items-center gap-1 align-middle shrink-0 self-center">
        {props.children}
        {button}
      </span>
    </Show>
  );
}
