import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import type { ComputerOffer } from '@service-auth/computers';
import { offerLine } from '../core/computer-display';

/** The computer on sale in one line: "4 vCPU · 8 GB · 100 GB · Included with your plan". */
export function ComputerOfferLine(props: { offer: ComputerOffer }) {
  return <p class="text-sm tabular-nums text-ink">{offerLine(props.offer)}</p>;
}

/** The offer line, shimmering while the offer loads. */
export function ComputerOfferSkeleton() {
  return (
    <ListSkeleton.Root label={t('computers.loadingOffer')} class="flex py-0.5">
      <ListSkeleton.Bar class="h-3 w-56 max-w-full" />
    </ListSkeleton.Root>
  );
}
