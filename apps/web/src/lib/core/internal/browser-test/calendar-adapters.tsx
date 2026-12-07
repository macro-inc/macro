import type { IUser } from '@core/user/types';
import { Avatar } from '@ui';
import type { JSX } from 'solid-js';
import { onboardingCacheHost } from './onboarding-contact-cache';

export { recipientEntityMapper } from '@core/user/combinedRecipient';
export {
  useContactDirectoryScope,
  useContactIdFilterSource,
  usePinnedContactUsers,
} from '../../../queries/contacts/use-directory';
export const getGraphqlSoupCacheHost = () =>
  new URLSearchParams(location.search).has('onboarding-contacts')
    ? onboardingCacheHost
    : undefined;
export { useQueryAccount } from './test-account';
export const emailToId = (email: string) => `macro|${email}`;
export const idToEmail = (id: string) => id.replace(/^macro\|/, '');
export {
  emailToMacroId,
  macroIdToEmail,
  tryMacroId,
} from '@core/user/macroId';
export {
  ENTITY_ICON_CONFIGS,
  getEntityIconType,
  getIconConfig,
} from '../../component/EntityIcon';
export const getDisplayName = (id: string | undefined | null) =>
  id ? idToEmail(id) : '';
export const getDisplayNameParts = (id: string | undefined | null) => ({
  firstName: '',
  lastName: '',
  fullName: getDisplayName(id),
});
export const idToDisplayName = (id: string) => getDisplayName(id);
export const useDisplayName = (id: string | undefined | null) =>
  [() => getDisplayName(id), { refetch: () => {}, mutate: () => {} }] as const;
export const getInitials = (
  firstName: string,
  lastName: string,
  email: string
) =>
  (
    firstName.slice(0, 1) + lastName.slice(0, 1) || email.slice(0, 1)
  ).toUpperCase();
export const getInitialsFromName = (
  name: string | null | undefined,
  email: string
) => getInitials(name ?? '', '', email);
export const isAgentAccount = (_id: string | undefined | null) => false;
export const useIsConnectedSecondaryInbox = () => () => false;
export const useUserId = () => () => 'macro|viewer@example.com';
export const useIsAuthenticated = () => () => true;
export const useUserInfo = () => () => ({
  id: 'macro|viewer@example.com',
  email: 'viewer@example.com',
  authenticated: true,
  permissions: [],
});
export const useUserContext = () => ({ userId: useUserId() });
export const useEmail = () => () => 'viewer@example.com';
export const useLicenseStatus = () => () => undefined;
export const useAuthor = () => () => 'viewer@example.com';
export const useTutorialCompleted = () => () => true;
export const useAiDataConsent = () => () => false;
export const useReferralCode = () => () => undefined;
export const useAugmentUserWithDmActivity = () => (user: IUser) => user;
export const UserTooltip = (props: { children?: JSX.Element }) =>
  props.children;
export const toast = { failure: (_message: string) => {} };

/** Only profile/navigation services are replaced; menu controls and contact
 * query/lookup state are the production implementations. */
export function EntityIcon() {
  return <span aria-hidden="true" />;
}
export function UserIcon(props: { name?: string }) {
  return (
    <Avatar size="sm">
      <Avatar.Fallback>{props.name?.slice(0, 1)}</Avatar.Fallback>
    </Avatar>
  );
}
export function useContactFilterSource(): never {
  throw new Error('Fixture must inject its contact source');
}

// The full share dialog also consumes display helpers beyond the recipient picker.
export * from '@core/user/displayName';
