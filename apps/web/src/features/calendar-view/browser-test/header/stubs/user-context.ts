export * from '../../../../../lib/core/context/user';

// No one is signed in: account-scoped reads (Search's people, the sidebar's
// lists) read nothing.
const SIGNED_OUT = {
  userInfo: () => undefined,
  isLoading: () => false,
  isAuthenticated: () => false,
  userId: () => undefined,
  email: () => undefined,
  permissions: () => [],
  author: () => 'Macro User',
  licenseStatus: () => undefined,
  tutorialCompleted: () => undefined,
  group: () => undefined,
  hasChromeExt: () => undefined,
  hasTrialed: () => undefined,
  aiDataConsent: () => false,
  referralCode: () => undefined,
};

export function useUserContext() {
  return SIGNED_OUT;
}
export function useIsAuthenticated() {
  return SIGNED_OUT.isAuthenticated;
}
export function useUserId() {
  return SIGNED_OUT.userId;
}
export function useEmail() {
  return SIGNED_OUT.email;
}
export function usePermissions() {
  return SIGNED_OUT.permissions;
}
export function useHasPermission() {
  return () => false;
}
export function useAuthor() {
  return SIGNED_OUT.author;
}
export function useLicenseStatus() {
  return SIGNED_OUT.licenseStatus;
}
export function useTutorialCompleted() {
  return SIGNED_OUT.tutorialCompleted;
}
export function useUserInfo() {
  return SIGNED_OUT.userInfo;
}
export function useAiDataConsent() {
  return SIGNED_OUT.aiDataConsent;
}
export function useReferralCode() {
  return SIGNED_OUT.referralCode;
}
