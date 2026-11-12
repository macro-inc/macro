import { ShowFeatureFlag } from '@app/lib/analytics/posthog';
import { interfaceLanguage, t } from '@app/lib/i18n';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { captureQueryAccount } from '@queries/auth/account-scope';
import { type Accessor, type ComponentProps, Show } from 'solid-js';
import type { TranslationCapabilities } from './context/translation-capabilities';
import { detectSameLanguage } from './queries/detect-language';
import { translateSegments } from './queries/translate-segments';
import { HtmlTranslation, TranslatedMarkdown } from './views/translation';

type MarkdownProps = ComponentProps<typeof StaticMarkdown> & {
  surface: 'channel' | 'email';
  enabled?: boolean;
  messageId?: string;
};

/** The flag gates all detector, target, and translation work, not just the button. */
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

export function EmailHtmlTranslation(props: {
  root: Accessor<ShadowRoot | undefined>;
  messageId?: string;
}) {
  return (
    <ShowFeatureFlag flag={enableMessageTranslation}>
      <HtmlTranslation
        root={props.root}
        capabilities={createTranslationCapabilities()}
        messageId={props.messageId}
      />
    </ShowFeatureFlag>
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
    detectLanguage: detectSameLanguage,
    translate: translateSegments,
    onError: () =>
      toast.failure(t('common.translationFailed'), {
        subtext: t('common.translationFailedDescription'),
      }),
  };
}
