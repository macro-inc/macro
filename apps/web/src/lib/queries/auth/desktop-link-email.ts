import { throwOnErr } from '@core/util/result';
import { authServiceClient } from '@service-auth/client';
import { useMutation } from '@tanstack/solid-query';

/** Emails the signed-in user a link to open their workspace on a computer. The server sends it once per address. */
export function useSendDesktopLinkEmailMutation() {
  return useMutation(() => ({
    mutationFn: async () => {
      await throwOnErr(
        async () => await authServiceClient.sendDesktopLinkEmail()
      );
    },
  }));
}
