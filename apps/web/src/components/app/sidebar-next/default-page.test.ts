import type { RemoteFlag } from '@core/constant/featureFlags';
import { describe, expect, it } from 'vitest';
import { resolveDefaultPage } from './default-page';
import { DEFAULT_HIDDEN_IDS } from './use-sidebar-prefs';

const prefs = (order: string[]) => ({
  hidden: new Set<string>(DEFAULT_HIDDEN_IDS),
  order,
  expanded: false,
});

describe('resolveDefaultPage', () => {
  it('opens a flagged top item while its flag has no answer yet', () => {
    const page = resolveDefaultPage(
      prefs(['external', 'mail', 'home']),
      () => undefined
    );
    expect(page.href).toBe('/external');
  });

  it('passes over a top item whose flag is off', () => {
    const answer = (flag: RemoteFlag) =>
      flag.key === 'enable-whatsapp-linked' ? false : undefined;
    const page = resolveDefaultPage(
      prefs(['external', 'mail', 'home']),
      answer
    );
    expect(page.id).toBe('mail');
  });
});
