import '../../../src/index.css';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { ContactEmailList } from '../../../src/features/crm/components/contact-email-property';
import type { ContactEmailChange } from '../../../src/features/crm/core/contact';

function CrmContactEmailFixture() {
  const [emails, setEmails] = createSignal([
    'first@example.com',
    'second@example.com',
    'third@example.com',
  ]);
  const [primary, setPrimary] = createSignal<string>('first@example.com');

  const change = async (email: string, kind: ContactEmailChange) => {
    if (kind === 'primary') {
      setPrimary(email);
      setEmails((list) => [email, ...list.filter((item) => item !== email)]);
    }
  };

  return (
    <div class="w-80 p-4">
      <ContactEmailList
        emails={emails()}
        primary={primary()}
        manageable
        companyEmail={undefined}
        change={change}
        errorMessage={() => 'error'}
      />
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <CrmContactEmailFixture />, root);
