import '../../../src/index.css';
import { ContactLinkedinList } from '@app/features/crm/components/contact-linkedin-property';
import { ContactRoleList } from '@app/features/crm/components/contact-role-property';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { ThrownResultError, thrownResultErrorHasCode } from '@core/util/result';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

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

const invalidValue = (error: unknown) =>
  thrownResultErrorHasCode(error, 'BAD_REQUEST');

function message(invalid: string) {
  return (error: unknown) =>
    invalidValue(error) ? invalid : 'Could not save this change. Try again.';
}

function CrmRoleLinkedinFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());

  const params = new URLSearchParams(location.search);
  const [role, setRole] = createSignal<string | null>(params.get('role'));
  const [url, setUrl] = createSignal<string | null>(params.get('linkedin'));
  const [linkedinSaves, setLinkedinSaves] = createSignal<string[]>([]);

  return (
    <main class="min-h-screen bg-panel p-6 text-ink">
      <section class="w-full max-w-sm rounded-xl border border-edge-muted bg-surface p-4">
        <h1 class="mb-3 text-xs font-medium text-ink-muted">Record details</h1>
        <div class="grid grid-cols-[6rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 text-xs">
          <span class="pt-1 text-ink-muted">Role</span>
          <ContactRoleList
            role={role()}
            errorMessage={message('Enter a role of up to 100 characters.')}
            invalidValue={invalidValue}
            save={async (next) => {
              await refuse();
              setRole(next);
            }}
          />
          <span class="pt-1 text-ink-muted">LinkedIn</span>
          <ContactLinkedinList
            url={url()}
            errorMessage={message(
              'Enter a LinkedIn profile link, such as linkedin.com/in/name.'
            )}
            invalidValue={invalidValue}
            save={async (next) => {
              setLinkedinSaves((saves) => [...saves, next ?? '']);
              await refuse();
              setUrl(next);
            }}
          />
        </div>
        <output data-testid="linkedin-saves" class="mt-3 block text-xs">
          {linkedinSaves().join(' ')}
        </output>
      </section>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <CrmRoleLinkedinFixture />, root);
