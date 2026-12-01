import { ToggleSwitch } from '@ui';
import { SettingsCard, SettingsRow, SettingsSection } from './primitives';

export const WHATSAPP_ON_MOBILE_LABEL = 'WhatsApp on mobile';

/** Delivery of messages from chats in other apps, such as linked WhatsApp. */
export function ExternalNotificationSettings(props: {
  whatsappOnMobile: boolean;
  disabled: boolean;
  onWhatsappOnMobileChange: (enabled: boolean) => void;
}) {
  return (
    <SettingsSection title="External">
      <SettingsCard>
        <SettingsRow
          label={WHATSAPP_ON_MOBILE_LABEL}
          description="Push WhatsApp messages to the Macro mobile app. Turn off if the WhatsApp app already alerts you. Desktop notifications and Inbox are unchanged."
        >
          <ToggleSwitch
            size="md"
            label={WHATSAPP_ON_MOBILE_LABEL}
            labelClass="sr-only"
            checked={props.whatsappOnMobile}
            disabled={props.disabled}
            onChange={props.onWhatsappOnMobileChange}
          />
        </SettingsRow>
      </SettingsCard>
    </SettingsSection>
  );
}
