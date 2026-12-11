import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSetAccountManagerScopesMutation } from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AccountManagerScope } from '@service-storage/generated/schemas/accountManagerScope';
import { createSignal } from 'solid-js';
import { ScopeDialog } from './scope-dialog';

/** The managed person changes what an approved or active grant reaches. */
export function EditScopesDialog(props: {
  grant: AccountManagerGrant;
  managerName: string;
  onClose: () => void;
}) {
  const setScopes = useSetAccountManagerScopesMutation();
  const [failed, setFailed] = createSignal(false);

  const save = async (scopes: AccountManagerScope[]) => {
    setFailed(false);
    try {
      await setScopes.mutateAsync({ id: props.grant.id, scopes });
      props.onClose();
    } catch {
      setFailed(true);
    }
  };

  return (
    <ScopeDialog
      title={t('accountManager.editAccess')}
      description={t('accountManager.editAccessDescription', {
        name: props.managerName,
      })}
      initial={props.grant.scopes}
      confirmLabel={t('accountManager.save')}
      pending={setScopes.isPending}
      failed={failed()}
      onConfirm={(scopes) =>
        fireAndForget(save(scopes), 'account-manager.edit-scopes')
      }
      onClose={() => props.onClose()}
    />
  );
}
