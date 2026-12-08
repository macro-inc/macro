import { t } from '@app/lib/i18n';
import { activeElement } from '@app/signal/focus';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { MobileCreateButton } from '@components/app/mobile/MobileCreateButton';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { isEditableInput } from '@core/util/isEditableInput';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { CrmWorkspaceMobileCreate } from '../core/mobile-create';

export type CrmMobileCreateAction = {
  label: string;
  ariaLabel: string;
  onClick: () => void;
};

/**
 * CRM workspace priority tiers inside `FloatRegion` (`region="accessory"`):
 * - `-1`: app-wide `MobilePageActionRow` (`MobilePageCreateButton`)
 * - `-0.8`: `CollectionPanes` detail fallback suppressor (narrow touch only
 *   wins when `list` is unmounted; wide touch lets `list` at `-0.75`/`-0.65` win)
 * - `-0.75`: `CrmWorkspaceView` list/pipeline pill or suppressor
 * - `-0.65`: child workspace views (Sales activity, generic pipeline entry)
 * - `-0.6`: CRM Settings suppressor
 * - `-0.5`: `RecordSection` inside an open Company or Contact detail
 * - `0`: screen composers
 */
export const CRM_DETAIL_FALLBACK_FLOAT_PRIORITY = -0.8;
const CRM_WORKSPACE_FLOAT_PRIORITY = -0.75;
export const CRM_SUBVIEW_FLOAT_PRIORITY = -0.65;
export const CRM_SETTINGS_FLOAT_PRIORITY = -0.6;

/**
 * Claims the phone floating create slot above the dock. Passing an undefined
 * `action` still claims the slot empty so the app-wide `-1` fallback cannot
 * bleed through.
 */
export function CrmMobileCreatePill(props: {
  action?: CrmMobileCreateAction;
  priority?: number;
}) {
  return (
    <FloatRegion
      region="accessory"
      priority={() => props.priority ?? CRM_WORKSPACE_FLOAT_PRIORITY}
      active={() =>
        !virtualKeyboardVisible() && !isEditableInput(activeElement())
      }
    >
      <Show when={props.action}>
        {(action) => (
          <div class="flex justify-end px-(--mobile-chrome-gutter)">
            <MobileCreateButton
              label={action().label}
              ariaLabel={action().ariaLabel}
              onClick={() => action().onClick()}
            />
          </div>
        )}
      </Show>
    </FloatRegion>
  );
}

/** Floating create pill owned by `CrmWorkspaceView`'s list pane. */
export function CrmWorkspaceMobileCreatePill(props: {
  mode: CrmWorkspaceMobileCreate;
  onCreateCompany: () => void;
  onCreateContact: () => void;
}) {
  const action = (): CrmMobileCreateAction | undefined =>
    match(props.mode)
      .with('company', () => ({
        label: t('mobile.company'),
        ariaLabel: t('mobile.newCompany'),
        onClick: props.onCreateCompany,
      }))
      .with('contact', () => ({
        label: t('create.contactLabel'),
        ariaLabel: t('mobile.newContact'),
        onClick: props.onCreateContact,
      }))
      .with('suppress', 'none', () => undefined)
      .exhaustive();
  return (
    <Show when={props.mode !== 'none'}>
      <CrmMobileCreatePill
        priority={CRM_WORKSPACE_FLOAT_PRIORITY}
        action={action()}
      />
    </Show>
  );
}
