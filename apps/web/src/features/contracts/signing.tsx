import { t } from '@app/lib/i18n';
import { downloadFile } from '@filesystem/download';
import { Show } from 'solid-js';
import {
  type SigningContext,
  SigningProvider,
} from './context/contracts-context';
import { linkSecretOf } from './primitives/link-secret';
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
 * packet. No account is needed, and no feature flag gates it: the recipient
 * is nobody the app knows, and the server alone decides whether a link opens
 * anything. `fragment` is the routed address's fragment, which carries the
 * link's secret.
 */
export function SigningPage(props: { fragment: string }) {
  const secret = () => linkSecretOf(props.fragment);
  return (
    // Keyed: another link opens its own session.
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
  );
}
