import { A } from '@solidjs/router';
import {
  type Component,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { HomepageClosing } from '../../features/marketing/components/HomepageClosing';
import { ProductPage } from '../../features/marketing/components/product/ProductPage';
import { setPageSeo } from '../utils/utilSeo';
import {
  type OfficialPartner,
  type OfficialPartnerStatus,
  readOfficialPartners,
} from './official-partners';
import './RouteOfficialPartners.css';

function statusLabel(status: OfficialPartnerStatus): string {
  if (status === 'accepted') return 'Accepted';
  if (status === 'suspended') return 'Suspended';
  return 'Applied';
}

export const RouteOfficialPartners: Component = () => {
  setPageSeo({
    title: 'Official partners — Macro',
    description:
      'Partners in the Macro partner program, from the partner database.',
    path: '/official-partners',
    noindex: true,
  });

  const [rows, setRows] = createSignal<OfficialPartner[] | null>(null);

  onMount(() => {
    const read = () => setRows(readOfficialPartners());
    read();
    const timer = window.setInterval(read, 1000);
    window.addEventListener('storage', read);
    onCleanup(() => {
      window.clearInterval(timer);
      window.removeEventListener('storage', read);
    });
  });

  return (
    <ProductPage>
      <header class="feature-page-hero email-page-hero official-partners-hero">
        <p class="email-page-hero-label">Partners</p>
        <h1>Official partners</h1>
        <p class="email-page-hero-description">
          Everyone in the partner database. Adding a partner in the app adds
          them here. The list stays in this browser.
        </p>
      </header>
      <section class="official-partners" aria-label="Official partners">
        <Show
          when={rows()}
          fallback={
            <p class="official-partners-empty">
              Partners added in the app show up here.
            </p>
          }
        >
          {(list) => (
            <Show
              when={list().length > 0}
              fallback={<p class="official-partners-empty">No partners yet.</p>}
            >
              <table>
                <thead>
                  <tr>
                    <th>Name</th>
                    <th>Company</th>
                    <th>Status</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={list()}>
                    {(partner) => (
                      <tr>
                        <th scope="row">{partner.name}</th>
                        <td>{partner.organization || '—'}</td>
                        <td>{statusLabel(partner.status)}</td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </Show>
          )}
        </Show>
        <p class="official-partners-note">
          <A href="/partners">Partner program</A>
        </p>
      </section>
      <HomepageClosing />
    </ProductPage>
  );
};
