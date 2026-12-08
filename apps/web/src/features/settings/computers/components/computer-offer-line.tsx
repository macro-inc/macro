import { t } from '@app/lib/i18n';
import type { ComputerOffer } from '@service-auth/computers';
import { Skeleton } from '@ui/components/Skeleton';
import { offerLine } from '../core/computer-display';

/** The computer on sale in one line: "4 vCPU · 8 GB · 100 GB · $40/month". */
export function ComputerOfferLine(props: { offer: ComputerOffer }) {
  return <p class="text-sm tabular-nums text-ink">{offerLine(props.offer)}</p>;
}

/** The offer line, shimmering while the offer loads. */
export function ComputerOfferSkeleton() {
  return (
    <Skeleton.Root label={t('computers.loadingOffer')} class="flex">
      <Skeleton.Line size="xs" width={224} class="max-w-full" />
    </Skeleton.Root>
  );
}
