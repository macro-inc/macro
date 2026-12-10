import '../../../src/index.css';
import {
  ContactPhoneChip,
  ContactPhonesList,
} from '@app/features/crm/components/contact-phones-property';
import type { CrmPhone } from '@app/features/crm/core/contact';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { ThrownResultError, thrownResultErrorHasCode } from '@core/util/result';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';

function formatReadable(phone: string): string {
  if (phone.startsWith('+1') && phone.length === 12) {
    const digits = phone.slice(2);
    return `+1 ${digits.slice(0, 3)}-${digits.slice(3, 6)}-${digits.slice(6)}`;
  }
  return phone;
}

function initialPhones(): CrmPhone[] {
  const params = new URLSearchParams(location.search);
  const raw = params.getAll('phone');
  return raw.map((phone) => ({ phone, formatted: formatReadable(phone) }));
}

/**
 * `?refuse=<code>` makes every save fail with that error code, as the server would.
 * With `&hold`, each refusal waits until the test calls `window.releaseSave()`.
 */
async function refuse() {
  const params = new URLSearchParams(location.search);
  const code = params.get('refuse');
  if (!code) return;
  if (params.has('hold')) {
    await new Promise<void>((resolve) => {
      (window as Window & { releaseSave?: () => void }).releaseSave = resolve;
    });
  }
  throw new ThrownResultError([{ code, message: code }]);
}

function CrmPhonePickerFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());

  const [phones, setPhones] = createSignal<CrmPhone[]>(initialPhones());
  const [savedLog, setSavedLog] = createSignal<string[]>([]);

  return (
    <main class="min-h-screen bg-panel p-6 text-ink">
      <div
        class="mb-4 flex flex-wrap items-center gap-2"
        aria-label="Contact details"
      >
        <For each={phones()}>
          {(phone) => <ContactPhoneChip phone={phone} />}
        </For>
      </div>
      <section class="w-full max-w-sm rounded-xl border border-edge-muted bg-surface p-4">
        <h1 class="mb-3 text-xs font-medium text-ink-muted">Record details</h1>
        <div class="grid grid-cols-[6rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 text-xs">
          <span class="pt-1 text-ink-muted">Phone</span>
          <ContactPhonesList
            phones={phones()}
            errorMessage={(error) =>
              thrownResultErrorHasCode(error, 'BAD_REQUEST')
                ? 'Enter a valid phone number.'
                : 'Could not save this change. Try again.'
            }
            invalidValue={(error) =>
              thrownResultErrorHasCode(error, 'BAD_REQUEST')
            }
            save={async (next) => {
              setSavedLog((prev) => [...prev, next.join(',')]);
              await refuse();
              setPhones(
                next.map((phone) => ({
                  phone,
                  formatted: formatReadable(phone),
                }))
              );
            }}
          />
        </div>
      </section>
      <output
        data-testid="saved-phones"
        class="mt-4 block font-mono text-xs text-ink-muted"
      >
        {phones()
          .map((item) => item.phone)
          .join(',')}
      </output>
      <output
        data-testid="saved-log"
        class="mt-1 block font-mono text-xs text-ink-muted"
      >
        {savedLog().join(' | ')}
      </output>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <CrmPhonePickerFixture />, root);
