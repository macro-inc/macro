import {
  StaticLexical,
  StaticMarkdown,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, type ComponentProps, type JSX, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { TranslationButton } from '../components/translation-button';
import type { MessageTranslation } from '../primitives/create-message-translation';
import type { createTranslation } from '../primitives/create-translation';

export function TranslatedMessageBody(
  props: ComponentProps<typeof StaticMarkdown> & {
    translation?: MessageTranslation;
  }
) {
  return (
    <Show
      when={props.translation?.translatedState()}
      fallback={<StaticMarkdown {...props} />}
    >
      {(state) => (
        <div ref={props.rootRef}>
          <StaticLexical
            serializedState={state()}
            theme={props.theme}
            singleLine={props.singleLine}
            promptBlocks={props.promptBlocks}
          />
        </div>
      )}
    </Show>
  );
}

export function MessageTranslationAction(props: {
  translation?: ReturnType<typeof createTranslation>;
  children?: JSX.Element;
}) {
  return (
    <Show when={props.translation?.visible()}>
      <span class="inline-flex items-center gap-1 align-middle shrink-0">
        {props.children}
        <TranslationControl translation={props.translation} surface="channel" />
      </span>
    </Show>
  );
}

export function TranslationControl(props: {
  translation?: ReturnType<typeof createTranslation>;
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
