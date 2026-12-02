import { applyPreferenceToggle } from '@notifications/apply-preference-toggle';
import {
  EMAIL_DIGEST_NOTIFICATION_TYPE,
  WHATSAPP_MOBILE_NOTIFICATION_TYPE,
} from '@notifications/notification-event-catalog';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { ExternalNotificationSettings } from './ExternalNotificationSettings';

afterEach(cleanup);

/** The settings page's wiring: checked unless the type is disabled. */
function renderWithPreferences(disabledTypes: string[]) {
  const [preferences, setPreferences] = createSignal({
    disabled_types: disabledTypes,
  });
  render(() => (
    <ExternalNotificationSettings
      whatsappOnMobile={
        !preferences().disabled_types.includes(
          WHATSAPP_MOBILE_NOTIFICATION_TYPE
        )
      }
      disabled={false}
      onWhatsappOnMobileChange={(enabled) =>
        setPreferences((current) =>
          applyPreferenceToggle(
            current,
            WHATSAPP_MOBILE_NOTIFICATION_TYPE,
            enabled
          )
        )
      }
    />
  ));
  return {
    preferences,
    toggle: () =>
      screen.getByRole('switch', {
        name: 'WhatsApp on mobile',
      }) as HTMLInputElement,
  };
}

describe('WhatsApp on mobile', () => {
  it('is on by default, under External', () => {
    const { toggle } = renderWithPreferences([]);
    expect(screen.getByText('External')).toBeTruthy();
    expect(toggle().checked).toBe(true);
  });

  it('is off once the WhatsApp mobile type is disabled', () => {
    const { toggle } = renderWithPreferences([
      WHATSAPP_MOBILE_NOTIFICATION_TYPE,
    ]);
    expect(toggle().checked).toBe(false);
  });

  it('disables only the WhatsApp mobile type when turned off', () => {
    const { preferences, toggle } = renderWithPreferences([
      EMAIL_DIGEST_NOTIFICATION_TYPE,
    ]);
    fireEvent.click(toggle());
    expect(preferences().disabled_types).toEqual([
      EMAIL_DIGEST_NOTIFICATION_TYPE,
      WHATSAPP_MOBILE_NOTIFICATION_TYPE,
    ]);
    expect(toggle().checked).toBe(false);

    fireEvent.click(toggle());
    expect(preferences().disabled_types).toEqual([
      EMAIL_DIGEST_NOTIFICATION_TYPE,
    ]);
    expect(toggle().checked).toBe(true);
  });
});
