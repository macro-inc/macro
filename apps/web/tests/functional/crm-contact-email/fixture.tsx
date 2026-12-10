import '../../../src/index.css';
import { ThrownResultError } from '@core/util/result';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { MobileDrawer } from '../../../src/components/app/mobile/MobileDrawer';
import { CompanyDomainList } from '../../../src/features/crm/components/company-domain-property';
import { ContactCompanyProperty } from '../../../src/features/crm/components/contact-company-property';
import { ContactEmailEditor } from '../../../src/features/crm/components/contact-email-editor';
import { ContactEmailList } from '../../../src/features/crm/components/contact-email-property';
import { createValueChange } from '../../../src/features/crm/components/value-change';
import type { ContactEmailChange } from '../../../src/features/crm/core/contact';

/**
 * `?refuse=<code>` makes every save fail with that error code, as the server would.
 * With `&hold`, each refusal waits until the test calls `window.releaseSave()`.
 * With `?refresh=hold`, a remove takes the address off at once, as the record's
 * cache does, then waits for `window.releaseSave()`, as the save does while it
 * refreshes the record's lists.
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

function CrmContactEmailFixture() {
  const [emails, setEmails] = createSignal([
    'second@example.com',
    'first@example.com',
    'third@example.com',
  ]);
  const [primary, setPrimary] = createSignal<string>('first@example.com');
  const [copiedLinks, setCopiedLinks] = createSignal<string[]>([]);
  const editorRequest = createValueChange<ContactEmailChange>(
    refuse,
    () => 'error'
  );

  const change = async (email: string, kind: ContactEmailChange) => {
    await refuse();
    if (
      kind === 'remove' &&
      new URLSearchParams(location.search).get('refresh') === 'hold'
    ) {
      setEmails((list) => list.filter((item) => item !== email));
      await new Promise<void>((resolve) => {
        (window as Window & { releaseSave?: () => void }).releaseSave = resolve;
      });
    }
    if (kind === 'primary') {
      setPrimary(email);
      setEmails((list) => [email, ...list.filter((item) => item !== email)]);
    }
  };

  const [detailsOpen, setDetailsOpen] = createSignal(false);
  // The record's touch details sheet, set up as the side panel sets it up.
  const details = () => (
    <>
      <button type="button" onClick={() => setDetailsOpen(true)}>
        Show details
      </button>
      <MobileDrawer
        side="bottom"
        open={detailsOpen()}
        onOpenChange={setDetailsOpen}
        preventScroll={false}
        preventScrollbarShift={false}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content aria-label="Item details">
            <MobileDrawer.Handle />
            <MobileDrawer.ScrollBody>
              <div class="flex flex-col gap-4 p-4">
                <ContactEmailList
                  emails={emails()}
                  primary={primary()}
                  manageable
                  companyEmail={undefined}
                  change={change}
                  errorMessage={() => 'error'}
                />
                <ContactCompanyProperty
                  surface="details"
                  companyId="company-1"
                  companyName="Example Co"
                  editable={false}
                  removable
                  lockedReason={undefined}
                  save={async () => {}}
                  openCompany={{ onMouseDown: () => {}, onClick: () => {} }}
                  errorMessage={() => 'error'}
                />
                <CompanyDomainList
                  domains={['primary.example', 'secondary.example']}
                  change={async () => {}}
                  errorMessage={() => 'error'}
                  copyLink={async () => true}
                />
              </div>
            </MobileDrawer.ScrollBody>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </>
  );

  return (
    <Show
      when={new URLSearchParams(window.location.search).get('details') !== '1'}
      fallback={details()}
    >
      <div class="flex flex-col gap-6 p-4">
        <section aria-label="Contact email list" class="w-80">
          <ContactEmailList
            emails={emails()}
            primary={primary()}
            manageable
            companyEmail={undefined}
            change={change}
            errorMessage={() => 'error'}
          />
        </section>
        <section aria-label="Contact email editor" class="w-80">
          <ContactEmailEditor
            emails={['second@example.com', 'first@example.com']}
            primary="first@example.com"
            manageable
            companyEmail={undefined}
            request={editorRequest}
            onClose={() => {}}
          />
        </section>
        <section aria-label="Company domain list" class="w-80">
          <CompanyDomainList
            domains={['primary.example', 'secondary.example']}
            change={async () => {}}
            errorMessage={() => 'error'}
            copyLink={async (url) => {
              setCopiedLinks((links) => [...links, url]);
              return true;
            }}
          />
          <output data-testid="copied-links">{copiedLinks().join(' ')}</output>
        </section>
      </div>
    </Show>
  );
}

const root = document.getElementById('root');
if (root) render(() => <CrmContactEmailFixture />, root);
