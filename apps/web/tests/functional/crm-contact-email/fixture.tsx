import '../../../src/index.css';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { CompanyDomainList } from '../../../src/features/crm/components/company-domain-property';
import { ContactEmailEditor } from '../../../src/features/crm/components/contact-email-editor';
import { ContactEmailList } from '../../../src/features/crm/components/contact-email-property';
import { createValueChange } from '../../../src/features/crm/components/value-change';
import type { ContactEmailChange } from '../../../src/features/crm/core/contact';

function CrmContactEmailFixture() {
  const [emails, setEmails] = createSignal([
    'second@example.com',
    'first@example.com',
    'third@example.com',
  ]);
  const [primary, setPrimary] = createSignal<string>('first@example.com');
  const [copiedLinks, setCopiedLinks] = createSignal<string[]>([]);
  const editorRequest = createValueChange<ContactEmailChange>(
    async () => {},
    () => 'error'
  );

  const change = async (email: string, kind: ContactEmailChange) => {
    if (kind === 'primary') {
      setPrimary(email);
      setEmails((list) => [email, ...list.filter((item) => item !== email)]);
    }
  };

  return (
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
  );
}

const root = document.getElementById('root');
if (root) render(() => <CrmContactEmailFixture />, root);
