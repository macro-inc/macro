import { UserCardTrigger } from '@core/component/UserCardTrigger';
import { emailToMacroId } from '@core/user/macroId';
import type { JSX } from 'solid-js';

interface Recipient {
  name?: string | null;
  email?: string | null;
}

interface EmailUserTooltipProps {
  recipient?: Recipient | null;
  children: JSX.Element;
  bold?: boolean;
  /** Fallback photo (e.g. a synced contact photo) when there's no Macro profile picture. */
  photoUrl?: string;
  /** Class for the trigger wrapping `children`. */
  triggerClass?: string;
}

/** The shared person card also opens as a sheet on touch devices. */
export function EmailUserTooltip(props: EmailUserTooltipProps) {
  return (
    <UserCardTrigger
      placement="bottom"
      triggerAs="span"
      triggerClass={props.triggerClass}
      trigger={props.children}
      user={{
        displayName: props.recipient?.name ?? props.recipient?.email ?? '',
        email: props.recipient?.email ?? undefined,
        id: props.recipient?.email
          ? emailToMacroId(props.recipient.email)
          : undefined,
        photoUrl: props.photoUrl,
      }}
    />
  );
}
