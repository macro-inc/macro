import { AccountManagerCardFrame } from '@app/features/account-manager/account-manager-card-frame';
import { useTeammateSidebar } from '@app/features/teammate-sidebar/context/teammate-sidebar';
import { lazyNamed } from '@core/util/lazyNamed';
import type { AccountManagerRequestDecoratorProps } from '@macro-inc/lexical-core';
import { Show, Suspense } from 'solid-js';

const AccountManagerCard = lazyNamed(
  () => import('@app/features/account-manager/account-manager-card'),
  'AccountManagerCard'
);

export function AccountManagerRequest(
  props: AccountManagerRequestDecoratorProps
) {
  const teammateSidebar = useTeammateSidebar();

  // In a teammate's DM the request lives in its sidebar's Access pane.
  return (
    <Show when={!teammateSidebar?.teammate()}>
      <Suspense fallback={<AccountManagerCardFrame />}>
        <AccountManagerCard grantId={props.grantId} />
      </Suspense>
    </Show>
  );
}
