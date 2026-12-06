import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { interfaceLanguage, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { captureQueryAccount } from '@queries/auth/account-scope';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { translateSegments } from '../queries/translate-segments';

export function createTranslationCapabilities() {
  const flag = useFeatureFlag(enableMessageTranslation);
  const userId = useUserId();
  const capabilities: TranslationCapabilities = {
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
    onAlreadyInTarget: (language) =>
      toast.success(
        t('common.alreadyInLanguage', {
          language:
            new Intl.DisplayNames([interfaceLanguage()], {
              type: 'language',
            }).of(language) ?? language,
        })
      ),
  };
  return { capabilities, enabled: () => flag().enabled };
}
