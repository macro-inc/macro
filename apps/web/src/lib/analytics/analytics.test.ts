import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  platform: 'web' as 'web' | 'ios' | 'android' | 'desktop',
  touch: false,
  distinctId: 'anon-id',
  identified: false,
  capture: vi.fn(),
  identify: vi.fn(),
  init: vi.fn(),
  group: vi.fn(),
  resetGroups: vi.fn(),
  groups: {} as Record<string, string>,
  unregister: vi.fn(),
  reset: vi.fn(),
  setPersonProperties: vi.fn(),
  setPersonPropertiesForFlags: vi.fn(),
  gtag: vi.fn(),
  fbq: vi.fn(),
  metaHost: 'localhost',
}));

vi.mock('./metaHost', () => ({
  isProductionMetaHost: () =>
    mocks.metaHost === 'macro.com' || mocks.metaHost === 'www.macro.com',
}));

vi.mock('@core/util/platform', () => ({
  getPlatform: () => mocks.platform,
  isTauri: () => mocks.platform !== 'web',
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock('@core/constant/featureFlags', () => ({
  DEV_MODE_ENV: false,
  LOCAL_ONLY: false,
  PROD_MODE_ENV: true,
}));
vi.mock('posthog-js', () => ({
  PostHog: class {
    capture = mocks.capture;
    identify = mocks.identify;
    get_distinct_id = () => mocks.distinctId;
    _isIdentified = () => mocks.identified;
    init = mocks.init;
    group = mocks.group;
    resetGroups = mocks.resetGroups;
    getGroups = () => mocks.groups;
    unregister = mocks.unregister;
    reset = mocks.reset;
    setPersonProperties = mocks.setPersonProperties;
    setPersonPropertiesForFlags = mocks.setPersonPropertiesForFlags;
  },
}));

beforeEach(() => {
  vi.resetModules();
  vi.clearAllMocks();
  vi.stubEnv('DEV', false);
  vi.stubEnv('VITE_POSTHOG_API_KEY', '');
  vi.stubGlobal('gtag', mocks.gtag);
  vi.stubGlobal('fbq', mocks.fbq);
  mocks.platform = 'web';
  mocks.touch = false;
  mocks.groups = {};
  mocks.distinctId = 'anon-id';
  mocks.identified = false;
  localStorage.clear();
  mocks.metaHost = 'localhost';
  mocks.identify.mockImplementation((id: string) => {
    // PostHog drops identify() when this browser is already identified as
    // someone else. Callers have to merge instead of switching.
    if (mocks.identified && mocks.distinctId !== id) return;
    mocks.distinctId = id;
    mocks.identified = true;
  });
});

afterEach(() => {
  document.head.replaceChildren();
  document.cookie =
    'macro_mobile_email_attribution=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/';
  window.history.replaceState({}, '', '/');
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function hasMetaPixel() {
  return document.head.innerHTML.includes('connect.facebook.net');
}

function hasGoogleTags() {
  return document.head.innerHTML.includes('googletagmanager.com');
}

describe('Native platform analytics', () => {
  it.each(['ios', 'android', 'desktop'] as const)(
    'does not load or call Meta or Google tags on %s, while keeping PostHog working',
    async (platform) => {
      mocks.platform = platform;
      // Native builds never install fbq or gtag. A missed guard would also
      // prevent the subsequent PostHog identify/pageview in the shared try
      // blocks.
      vi.stubGlobal('fbq', undefined);
      vi.stubGlobal('gtag', undefined);
      const error = vi.spyOn(console, 'error').mockImplementation(() => {});
      const { analytics } = await import('./analytics');

      analytics.initializeProviders();
      expect(hasMetaPixel()).toBe(false);
      expect(hasGoogleTags()).toBe(false);
      expect(document.head.querySelector('noscript')).toBeNull();

      analytics.trackMeta('Lead');
      analytics.track('test_event', {}, ['meta-pixel', 'ga', 'posthog']);
      analytics.trackGoogleConversion('signup', { transaction_id: 'u' });
      analytics.identify('test-user', {});
      analytics.pageView('Inbox');
      analytics.reset();

      expect(mocks.identify).toHaveBeenCalledWith('test-user', {});
      expect(mocks.capture).toHaveBeenCalledWith(
        'test_event',
        expect.any(Object),
        undefined
      );
      expect(mocks.capture).toHaveBeenCalledWith(
        '$pageview',
        expect.objectContaining({ $title: 'Inbox' })
      );
      expect(mocks.reset).toHaveBeenCalled();
      expect(error).not.toHaveBeenCalled();
    }
  );

  it('loads Google tags and sends every Google call on web', async () => {
    const { analytics } = await import('./analytics');

    expect(hasGoogleTags()).toBe(true);
    analytics.track('test_event', {}, ['ga']);
    analytics.trackGoogleConversion('signup', { transaction_id: 'u' });
    analytics.identify('test-user', {});
    analytics.pageView('Inbox');
    analytics.reset();

    expect(mocks.gtag).toHaveBeenCalledWith(
      'event',
      'test_event',
      expect.any(Object)
    );
    expect(mocks.gtag).toHaveBeenCalledWith(
      'event',
      'conversion',
      expect.objectContaining({ transaction_id: 'u' })
    );
    expect(mocks.gtag).toHaveBeenCalledWith(
      'config',
      expect.any(String),
      expect.objectContaining({ user_id: 'test-user' })
    );
    expect(mocks.gtag).toHaveBeenCalledWith(
      'event',
      'page_view',
      expect.objectContaining({ page_title: 'Inbox' })
    );
    expect(mocks.gtag).toHaveBeenCalledWith('config', expect.any(String), {
      user_id: undefined,
    });
  });
});

describe('Meta pixel on web', () => {
  it.each([false, true])(
    'keeps Meta initialization and tracking on web (touch: %s)',
    async (touch) => {
      mocks.touch = touch;
      mocks.metaHost = 'macro.com';
      const { analytics } = await import('./analytics');
      expect(hasMetaPixel()).toBe(true);

      analytics.trackMeta('Lead', {}, { eventID: 'test-lead' });
      analytics.track('test_custom_event', {}, ['meta-pixel']);
      analytics.identify('test-user', {});
      analytics.pageView('Inbox');

      expect(mocks.fbq).toHaveBeenCalledWith(
        'track',
        'Lead',
        expect.objectContaining({
          macro_device: touch ? 'mobile-web' : 'desktop-web',
        }),
        { eventID: 'test-lead' }
      );
      expect(mocks.fbq).toHaveBeenCalledWith(
        'trackCustom',
        'test_custom_event',
        expect.any(Object),
        undefined
      );
      expect(mocks.fbq).toHaveBeenCalledWith(
        'init',
        expect.any(String),
        expect.objectContaining({ external_id: 'test-user' })
      );
      expect(mocks.fbq).toHaveBeenCalledWith(
        'track',
        'PageView',
        expect.objectContaining({ content_name: 'Inbox' })
      );
    }
  );

  it.each([
    'dev.macro.com',
    'staging.macro.com',
    'branch-abc-preview.macro.com',
    'macro-dev.zeta.health',
    'localhost',
  ])('does not load or call the production pixel on %s', async (hostname) => {
    mocks.metaHost = hostname;
    const { analytics } = await import('./analytics');

    expect(hasMetaPixel()).toBe(false);
    analytics.trackMeta('CompleteRegistration', {}, { eventID: 'signup:1' });
    analytics.pageView('Inbox');
    analytics.identify('user', { email: 'user@example.com' });

    expect(mocks.fbq).not.toHaveBeenCalled();
  });
});

describe('PostHog flag environment', () => {
  it('sends the build environment with flag requests from load and after reset', async () => {
    vi.stubEnv('VITE_POSTHOG_API_KEY', 'test-key');
    const { analytics } = await import('./analytics');
    const { loaded } = mocks.init.mock.calls[0][1];

    // posthog-js calls `loaded` before its first `/flags` request.
    loaded({ setPersonPropertiesForFlags: mocks.setPersonPropertiesForFlags });
    expect(mocks.setPersonPropertiesForFlags).toHaveBeenLastCalledWith(
      { environment: 'prod' },
      false
    );

    mocks.setPersonPropertiesForFlags.mockClear();
    analytics.reset();
    expect(mocks.reset).toHaveBeenCalled();
    expect(mocks.setPersonPropertiesForFlags).toHaveBeenCalledWith(
      { environment: 'prod' },
      false
    );
    expect(mocks.reset.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.setPersonPropertiesForFlags.mock.invocationCallOrder[0]
    );
  });
});

describe('PostHog exception frames', () => {
  it('overwrites persisted document identity on automatic events, including after reset', async () => {
    vi.stubEnv('VITE_POSTHOG_API_KEY', 'test-key');
    const { analytics } = await import('./analytics');
    const { frontendInstanceId } = await import(
      '@app/observability/frontend-instance'
    );
    const beforeSend = mocks.init.mock.calls[0][1].before_send;
    for (const event of ['$pageview', '$exception']) {
      analytics.reset();
      expect(
        beforeSend({
          event,
          properties: { frontend_instance_id: 'old-document' },
        }).properties.frontend_instance_id
      ).toBe(frontendInstanceId);
    }
  });
  it.each([
    ['desktop', false, 'desktop-app'],
    ['ios', true, 'mobile-app'],
    ['web', true, 'mobile-web'],
    ['web', false, 'desktop-web'],
  ] as const)(
    'adds the device to PostHog events on %s (touch: %s)',
    async (platform, touch, device) => {
      mocks.platform = platform;
      mocks.touch = touch;
      vi.stubEnv('VITE_POSTHOG_API_KEY', 'test-key');
      await import('./analytics');
      const beforeSend = mocks.init.mock.calls[0][1].before_send;
      for (const event of ['$exception', '$autocapture', '$web_vitals']) {
        expect(beforeSend({ event, properties: {} }).properties).toMatchObject({
          macro_device: device,
          macro_environment: 'prod',
        });
      }
    }
  );

  it('keeps the device an event already carries', async () => {
    vi.stubEnv('VITE_POSTHOG_API_KEY', 'test-key');
    await import('./analytics');
    const beforeSend = mocks.init.mock.calls[0][1].before_send;
    expect(
      beforeSend({
        event: 'search_performed',
        properties: { macro_device: 'mobile-web', macro_environment: 'dev' },
      }).properties
    ).toMatchObject({ macro_device: 'mobile-web', macro_environment: 'dev' });
  });

  async function beforeSendException(value: string, filenames: string[]) {
    vi.stubEnv('VITE_POSTHOG_API_KEY', 'test-key');
    await import('./analytics');
    const beforeSend = mocks.init.mock.calls[0][1].before_send;
    return beforeSend({
      event: '$exception',
      properties: {
        $exception_values: [value],
        $exception_list: [
          {
            type: 'Error',
            value,
            stacktrace: {
              type: 'raw',
              frames: filenames.map((filename) => ({
                platform: 'web:javascript',
                filename,
                lineno: 27,
                colno: 40048,
              })),
            },
          },
        ],
      },
    });
  }

  async function sendException(filenames: string[]) {
    const event = await beforeSendException('boom', filenames);
    return event.properties.$exception_list[0].stacktrace.frames.map(
      (frame: { filename: string }) => frame.filename
    );
  }

  it('drops the ResizeObserver loop warning, which browsers report with a trailing period', async () => {
    expect(
      await beforeSendException(
        'ResizeObserver loop completed with undelivered notifications.',
        ['https://macro.com/app/app-gifhAVYj.js']
      )
    ).toBeNull();
  });

  it('drops errors thrown by browser extensions', async () => {
    expect(
      await beforeSendException(
        "Cannot read properties of undefined (reading 'M_ID')",
        [
          'https://macro.com/app/app-gifhAVYj.js',
          'chrome-extension://eppiocemhmnlbhjplcgkofciiegomcon/content.js',
        ]
      )
    ).toBeNull();
  });

  it('keeps app errors that only pass through an extension frame', async () => {
    expect(
      await beforeSendException('boom', [
        'chrome-extension://eppiocemhmnlbhjplcgkofciiegomcon/content.js',
        'https://macro.com/app/app-gifhAVYj.js',
      ])
    ).not.toBeNull();
  });

  it.each(['ios', 'android', 'desktop'] as const)(
    'points %s bundle frames at the public web bundle so PostHog can fetch its source map',
    async (platform) => {
      mocks.platform = platform;

      expect(
        await sendException([
          'tauri://localhost/app/app-xMZRw8gs.js',
          'https://tauri.localhost/app/chunk-AbC123.js',
          'http://tauri.localhost/app/chunk-AbC123.js',
          'tauri://localhost',
          'https://cdn.example.com/app/vendor.js',
        ])
      ).toEqual([
        'https://macro.com/app/app-xMZRw8gs.js',
        'https://macro.com/app/chunk-AbC123.js',
        'https://macro.com/app/chunk-AbC123.js',
        'tauri://localhost',
        'https://cdn.example.com/app/vendor.js',
      ]);
    }
  );

  it('leaves web frames untouched', async () => {
    expect(
      await sendException(['https://macro.com/app/app-gifhAVYj.js'])
    ).toEqual(['https://macro.com/app/app-gifhAVYj.js']);
  });
});

describe('interface language', () => {
  it('records the language once, and again when it changes', async () => {
    const { analytics } = await import('./analytics');

    analytics.setInterfaceLanguage('de');
    analytics.setInterfaceLanguage('de');
    analytics.setInterfaceLanguage('ja');

    expect(mocks.setPersonProperties.mock.calls).toEqual([
      [{ interface_language: 'de' }],
      [{ interface_language: 'ja' }],
    ]);
  });

  it('records the same language again after logout resets PostHog', async () => {
    const { analytics } = await import('./analytics');

    analytics.setInterfaceLanguage('de');
    analytics.reset();
    analytics.setInterfaceLanguage('de');

    expect(mocks.reset).toHaveBeenCalledTimes(1);
    expect(mocks.setPersonProperties).toHaveBeenCalledTimes(2);
  });
});

describe('PostHog team group', () => {
  const team = {
    id: '00000000-0000-0000-0000-000000000001',
    name: 'Acme',
    enterprise: false,
  };

  it('groups events by team, re-sending only when the team changes', async () => {
    const { analytics } = await import('./analytics');

    analytics.setTeamGroup(team);
    analytics.setTeamGroup(team);
    analytics.setTeamGroup({ ...team, name: 'Acme Inc' });

    expect(mocks.group.mock.calls).toEqual([
      ['team', team.id, { name: 'Acme', enterprise: false }],
      ['team', team.id, { name: 'Acme Inc', enterprise: false }],
    ]);
  });

  it('sets the group again after logout resets PostHog', async () => {
    const { analytics } = await import('./analytics');

    analytics.setTeamGroup(team);
    analytics.reset();
    analytics.setTeamGroup(team);

    expect(mocks.reset).toHaveBeenCalledTimes(1);
    expect(mocks.group).toHaveBeenCalledTimes(2);
  });

  it('clears the team group only when one is set', async () => {
    const { analytics } = await import('./analytics');

    analytics.clearTeamGroup();
    expect(mocks.resetGroups).not.toHaveBeenCalled();

    mocks.groups = { team: team.id };
    analytics.clearTeamGroup();
    expect(mocks.resetGroups).toHaveBeenCalledTimes(1);
  });
});

describe('mobile capture linked to the account', () => {
  it('merges the normalized email into the account after identify', async () => {
    const { analytics } = await import('./analytics');
    analytics.identify('macro|person@example.com', {
      email: 'Person@Example.com',
    });

    expect(mocks.identify).toHaveBeenCalledWith('macro|person@example.com', {
      email: 'person@example.com',
    });
    expect(mocks.gtag).toHaveBeenCalledWith(
      'config',
      expect.any(String),
      expect.objectContaining({
        user_id: 'macro|person@example.com',
        email: 'person@example.com',
      })
    );
    expect(mocks.capture).toHaveBeenCalledWith('$merge_dangerously', {
      alias: 'person@example.com',
    });
    expect(mocks.distinctId).toBe('macro|person@example.com');

    analytics.identify('macro|person@example.com', {
      email: 'Person@Example.com',
    });
    expect(mocks.capture).toHaveBeenCalledTimes(1);
  });

  it('merges the account into a browser already identified as that email', async () => {
    mocks.distinctId = 'person@example.com';
    mocks.identified = true;
    const { analytics } = await import('./analytics');

    analytics.identify('macro|person@example.com', {
      email: 'Person@Example.com',
    });

    expect(mocks.distinctId).toBe('person@example.com');
    expect(mocks.capture).toHaveBeenCalledWith('$merge_dangerously', {
      alias: 'macro|person@example.com',
    });
  });

  it('does not merge a browser identified as a different account', async () => {
    mocks.distinctId = 'macro|other@example.com';
    mocks.identified = true;
    const { analytics } = await import('./analytics');

    analytics.linkMobileCapturePerson(
      'macro|person@example.com',
      'person@example.com'
    );

    expect(mocks.capture).not.toHaveBeenCalled();
  });

  it('sets mobile-capture properties once and does not merge the email into itself', async () => {
    const { analytics } = await import('./analytics');
    analytics.identify('visitor@example.com', {
      email: 'Visitor@Example.com',
      setOnce: {
        mobile_capture_at: '2026-10-14T12:00:00.000Z',
        mobile_capture_device: 'mobile',
      },
    });

    expect(mocks.identify).toHaveBeenCalledWith(
      'visitor@example.com',
      { email: 'visitor@example.com' },
      {
        mobile_capture_at: '2026-10-14T12:00:00.000Z',
        mobile_capture_device: 'mobile',
      }
    );
    expect(mocks.capture).not.toHaveBeenCalled();
  });
});

describe('mobile email signup attribution', () => {
  it('copies the desktop link parameters onto the person and does not apply them again', async () => {
    window.history.replaceState(
      {},
      '',
      '/app/signup?signup_flow=mobile_email&utm_source=facebook&utm_campaign=spring'
    );
    const { rememberMobileEmailAttribution } = await import(
      './signupAttribution'
    );
    rememberMobileEmailAttribution();
    window.history.replaceState({}, '', '/app/onboarding');

    const { analytics } = await import('./analytics');
    analytics.identify('user-id', {});

    expect(mocks.setPersonProperties).toHaveBeenCalledWith(
      {
        signup_flow: 'mobile_email',
        utm_source: 'facebook',
        utm_campaign: 'spring',
      },
      {
        $initial_signup_flow: 'mobile_email',
        $initial_utm_source: 'facebook',
        $initial_utm_campaign: 'spring',
      }
    );
    expect(mocks.setPersonProperties).toHaveBeenCalledTimes(1);

    analytics.identify('other-user', {});
    expect(mocks.setPersonProperties).toHaveBeenCalledTimes(1);
  });

  it('keeps the desktop link parameters when applying them fails', async () => {
    window.history.replaceState(
      {},
      '',
      '/app/signup?signup_flow=mobile_email&utm_source=facebook'
    );
    const { rememberMobileEmailAttribution, mobileEmailPersonProperties } =
      await import('./signupAttribution');
    rememberMobileEmailAttribution();
    window.history.replaceState({}, '', '/app/onboarding');
    mocks.setPersonProperties.mockImplementationOnce(() => {
      throw new Error('posthog down');
    });
    vi.spyOn(console, 'error').mockImplementation(() => {});

    const { analytics } = await import('./analytics');
    analytics.identify('user-id', {});

    expect(mobileEmailPersonProperties()?.set.utm_source).toBe('facebook');
  });
});
