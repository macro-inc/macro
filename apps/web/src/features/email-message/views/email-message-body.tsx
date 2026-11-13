import {
  EmailHtmlTranslation,
  TranslatableMarkdown,
} from '@app/features/message-translation/message-translation';
import { channelTheme } from '@core/component/LexicalMarkdown/theme';
import DotsThree from '@icon/system/regular/dots-three.svg';
import { Button, cn } from '@ui';
import { Match, Show, Switch } from 'solid-js';

import { useEmailRenderingContext } from '../context/email-rendering-context';
import {
  createEmailMessageBody,
  type EmailMessageBodyProps,
} from '../primitives/email-message-body';
export function EmailMessageBody(props: EmailMessageBodyProps) {
  const {
    showFullHTML,
    setShowFullHTML,
    host,
    translationRoot,
    hasHiddenReplyStructure,
  } = createEmailMessageBody(props, useEmailRenderingContext());
  return (
    <div
      class="ph-no-capture flex flex-col [&_.md-p:first-child]:mt-0 [&_.md-p:last-child]:mb-0"
      onPointerDown={() => {
        if (!props.isBodyExpanded() && props.message.db_id) {
          props.setExpandedMessageBody(props.message.db_id);
          props.setFocusedMessageId(props.message.db_id);
        } else if (props.message.db_id) {
          props.setFocusedMessageId(props.message.db_id);
        }
      }}
    >
      <div
        class="relative min-w-0 w-full"
        classList={{
          isPersonal: props.isPersonal,
          'line-clamp-3': !props.isBodyExpanded(),
        }}
      >
        <Switch>
          {/* If available, we use body_macro to render "Macro-fied" email content in static markdown with, e.g. correctly styled document mentions. */}
          <Match when={!showFullHTML() && props.message.body_macro}>
            {(bodyMacro) => {
              return (
                <TranslatableMarkdown
                  markdown={bodyMacro()}
                  theme={channelTheme}
                  target="internal"
                  surface="email"
                  messageId={props.message.db_id ?? undefined}
                  controlMount={props.translationMount}
                  enabled={props.translationEnabled}
                />
              );
            }}
          </Match>
          <Match when={!props.message.body_html_sanitized}>
            <TranslatableMarkdown
              markdown={props.message.body_text ?? ''}
              theme={channelTheme}
              target="internal"
              surface="email"
              messageId={props.message.db_id ?? undefined}
              controlMount={props.translationMount}
              enabled={props.translationEnabled}
            />
          </Match>
          <Match when={true}>
            <EmailHtmlTranslation
              root={translationRoot}
              messageId={props.message.db_id ?? undefined}
              controlMount={props.translationMount}
              enabled={props.translationEnabled}
            />
            {host()}
          </Match>
        </Switch>
        <Show when={!showFullHTML() && hasHiddenReplyStructure()}>
          <div class="flex items-center mt-1.5 mb-2">
            <Button
              aria-label="Show quoted text"
              tooltip="Show quoted text"
              variant="ghost"
              size="icon-sm"
              onClick={() => setShowFullHTML(true)}
              class={cn(
                'text-ink-extra-muted hover:text-ink-muted',
                props.isFocused ? 'hover:bg-surface' : 'hover:bg-active'
              )}
            >
              <DotsThree class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
            </Button>
          </div>
        </Show>
      </div>
    </div>
  );
}
