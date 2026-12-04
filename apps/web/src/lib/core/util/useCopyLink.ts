import { toast } from '@core/component/Toast/Toast';
import { useReferralCode } from '@core/context/user';

/**
 * Returns a function that copies a link tagged with the user's referral code.
 * It resolves to whether the link reached the clipboard and reports only
 * failures: its callers are on-screen copy controls (`CopyButton`), which
 * confirm success in place.
 */
export function useCopyLink() {
  const referralCode = useReferralCode();

  return async (link: string) => {
    const url = new URL(link);
    const code = referralCode();
    if (code) url.searchParams.set('referral_code', code);
    try {
      await navigator.clipboard.writeText(url.toString());
    } catch {
      toast.failure('Could not copy link');
      return false;
    }
    return true;
  };
}
