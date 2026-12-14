import { describe, expect, it } from 'vitest';
import {
  dismissPreviousApps,
  previousAppPromptId,
  previousAppsNoticeShown,
} from './previous-apps-dismissal';

const NOTION = { slug: 'notion' };
const SLACK = { slug: 'slack' };
const LINEAR = { slug: 'linear' };

/** Dismissals kept like the server keeps them: a list of prompt ids. */
function store(loaded = true) {
  const ids: string[] = [];
  return {
    ids,
    isDismissed: (id: string) => (loaded ? ids.includes(id) : undefined),
    dismiss: (id: string) => {
      ids.push(id);
    },
  };
}

describe('previousAppPromptId', () => {
  it('fits any slug into the server prompt id alphabet and length', () => {
    expect(previousAppPromptId('notion')).toBe('previous-app:notion');
    const odd = previousAppPromptId(`Google Drive.${'x'.repeat(80)}`);
    expect(odd).toMatch(/^[a-z0-9][a-z0-9:_-]{0,63}$/);
    expect(odd.startsWith('previous-app:google-drive-')).toBe(true);
  });
});

describe('previousAppsNoticeShown', () => {
  it('shows until dismissed, and stays dismissed as apps are reconnected', () => {
    const dismissals = store();
    expect(
      previousAppsNoticeShown([NOTION, SLACK], dismissals.isDismissed)
    ).toBe(true);

    dismissPreviousApps([NOTION, SLACK], dismissals.dismiss);

    expect(
      previousAppsNoticeShown([NOTION, SLACK], dismissals.isDismissed)
    ).toBe(false);
    expect(previousAppsNoticeShown([SLACK], dismissals.isDismissed)).toBe(
      false
    );
    expect(previousAppsNoticeShown([], dismissals.isDismissed)).toBe(false);
  });

  it('shows again when an app it never named needs reconnecting', () => {
    const dismissals = store();
    dismissPreviousApps([NOTION], dismissals.dismiss);

    expect(
      previousAppsNoticeShown([NOTION, LINEAR], dismissals.isDismissed)
    ).toBe(true);
  });

  it('waits for dismissals to load before deciding', () => {
    expect(previousAppsNoticeShown([NOTION], store(false).isDismissed)).toBe(
      undefined
    );
  });
});
