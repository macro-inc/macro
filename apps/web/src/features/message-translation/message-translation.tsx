import { ShowFeatureFlag } from '@app/lib/analytics/posthog';
import { interfaceLanguage, t } from '@app/lib/i18n';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { captureQueryAccount } from '@queries/auth/account-scope';
import { type Accessor, type ComponentProps, type JSX, Show } from 'solid-js';
import type { TranslationCapabilities } from './context/translation-capabilities';
import { translateSegments } from './queries/translate-segments';
import {
  HtmlTranslation,
  MarkdownTranslationScope,
  TranslatedMarkdown,
} from './views/translation';

export {
  MarkdownTranslationAction,
  ScopedTranslationMarkdown,
} from './views/translation';

type MarkdownProps = ComponentProps<typeof StaticMarkdown> & {
  surface: 'channel' | 'email';
  enabled?: boolean;
  messageId?: string;
  sourceLanguage?: string | null;
  controlMount?: Accessor<HTMLElement | undefined>;
};

/** The flag gates target extraction and translation work, not just the button. */
export function TranslatableMarkdown(props: MarkdownProps) {
  return (
    <Show
      when={props.enabled !== false}
      fallback={<StaticMarkdown {...props} />}
    >
      <ShowFeatureFlag
        flag={enableMessageTranslation}
        fallback={<StaticMarkdown {...props} />}
      >
        <TranslatedMarkdown
          {...props}
          capabilities={createTranslationCapabilities()}
        />
      </ShowFeatureFlag>
    </Show>
  );
}

/** Channels share translation state between the timestamp action and body. */
export function ChannelMessageTranslation(props: {
  enabled: boolean;
  messageId: string;
  children: JSX.Element;
  sourceLanguage?: string | null;
}) {
  return (
    <Show when={props.enabled} fallback={props.children}>
      <ShowFeatureFlag
        flag={enableMessageTranslation}
        fallback={props.children}
      >
        <MarkdownTranslationScope
          surface="channel"
          messageId={props.messageId}
          sourceLanguage={props.sourceLanguage}
          capabilities={createTranslationCapabilities()}
        >
          {props.children}
        </MarkdownTranslationScope>
      </ShowFeatureFlag>
    </Show>
  );
}

export function EmailHtmlTranslation(props: {
  root: Accessor<ShadowRoot | undefined>;
  messageId?: string;
  sourceLanguage?: string | null;
  controlMount?: Accessor<HTMLElement | undefined>;
  enabled?: boolean;
}) {
  return (
    <Show when={props.enabled !== false}>
      <ShowFeatureFlag flag={enableMessageTranslation}>
        <HtmlTranslation
          root={props.root}
          capabilities={createTranslationCapabilities()}
          messageId={props.messageId}
          sourceLanguage={props.sourceLanguage}
          controlMount={props.controlMount}
        />
      </ShowFeatureFlag>
    </Show>
  );
}

function createTranslationCapabilities(): TranslationCapabilities {
  const userId = useUserId();
  return {
    language: interfaceLanguage,
    scope: () => {
      const account = captureQueryAccount(userId());
      return account ? `${account.userId}:${account.session}` : undefined;
    },
    translate: translateSegments,
    onError: () =>
      toast.failure(t('common.translationFailed'), {
        subtext: t('common.translationFailedDescription'),
      }),
  };
}
