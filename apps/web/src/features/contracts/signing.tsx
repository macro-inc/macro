import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { enableContracts } from '@core/constant/featureFlags';
import { downloadFile } from '@filesystem/download';
import { Show } from 'solid-js';
import {
  type SigningContext,
  SigningProvider,
} from './context/contracts-context';
import { createLinkSecret } from './primitives/link-secret';
import { createAppSigning } from './queries/app-contracts';
import { SignerPortal } from './views/signer-portal';

function Signing(props: { secret: string }) {
  const signing: SigningContext = {
    ...createAppSigning(props.secret),
    saveFile: async (file, name) => (await downloadFile(file, name)).saved,
  };
  return (
    <SigningProvider value={signing}>
      <SignerPortal />
    </SigningProvider>
  );
}

/**
 * The public page a packet's link opens: to sign, or to read a completed
 * packet. No account is needed. The link's secret is the address's fragment.
 */
export function SigningPage() {
  const secret = createLinkSecret();
  const flag = useFeatureFlag(enableContracts, {
    enabledWhenUnreachable: true,
  });
  return (
    <Show
      when={flag().enabled}
      fallback={
        <p class="p-12 text-center text-sm text-ink-muted">
          {flag().loading
            ? t('contracts.loadingDocument')
            : t('contracts.signingUnavailable')}
        </p>
      }
    >
      {/* Keyed: another link opens its own session. */}
      <Show
        when={secret()}
        keyed
        fallback={
          <p class="p-12 text-center text-sm text-ink-muted">
            {t('contracts.signingUnavailable')}
          </p>
        }
      >
        {(link) => <Signing secret={link} />}
      </Show>
    </Show>
  );
}
