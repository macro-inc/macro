import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import type { JSX } from 'solid-js';

/** A block's details in a sheet, as event details are on a phone. */
export function SessionDetailsSheet(props: {
  title: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  return (
    <MobileDrawer
      side="bottom"
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      preventScroll={false}
      preventScrollbarShift={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content aria-label={props.title} class="overflow-hidden">
          <MobileDrawer.Handle class="pb-1" />
          <MobileDrawer.ScrollBody class="px-6 pb-6">
            {props.children}
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
