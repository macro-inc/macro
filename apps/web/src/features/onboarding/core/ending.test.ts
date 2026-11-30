import { DEFAULT_ROUTE } from '@app/constants/defaultRoute';
import { describe, expect, it } from 'vitest';
import { onboardingEnding } from './ending';

const HANDOFF = {
  challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM',
  handoffId: '01938f2e-7c4a-7b3e-9a51-2f6d8c0e4b17',
  savedAt: 0,
  signedOut: true,
};

describe('onboardingEnding', () => {
  it('hands the session back to the app that started the sign-up', () => {
    for (const phoneBrowserJustFinished of [true, false])
      expect(
        onboardingEnding({
          target: DEFAULT_ROUTE,
          appHandoff: HANDOFF,
          phoneBrowserJustFinished,
        })
      ).toEqual({ t: 'app', handoff: HANDOFF });
  });

  it('lets a deep link (an invite to accept) come first', () => {
    expect(
      onboardingEnding({
        target: '/team-invite/abc',
        appHandoff: HANDOFF,
        phoneBrowserJustFinished: false,
      })
    ).toBeUndefined();
  });

  it('shows a phone browser the desktop screen once, as it finishes', () => {
    expect(
      onboardingEnding({
        target: '/inbox',
        appHandoff: undefined,
        phoneBrowserJustFinished: true,
      })
    ).toEqual({ t: 'desktop', target: '/inbox' });
  });

  it('otherwise enters the web app', () => {
    expect(
      onboardingEnding({
        target: DEFAULT_ROUTE,
        appHandoff: undefined,
        phoneBrowserJustFinished: false,
      })
    ).toBeUndefined();
  });
});
