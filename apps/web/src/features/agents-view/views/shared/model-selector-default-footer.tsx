import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowRight from '@icon/system/regular/arrow-right.svg';
import { Button } from '@ui';
import { cn } from '@ui/utils/classname';
import { type JSX, Match, Show, Switch } from 'solid-js';
import type { SelectorDefaultsState } from '../../components/unified-model-selector/root';

/** A text-only link action, matching See all. */
function FooterLink(props: {
  mobile?: boolean;
  trailingArrow?: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  return (
    <Button
      variant="link"
      size="xs"
      class={cn(
        'h-4 min-h-0 shrink-0 gap-0.5 p-0 leading-4 not-data-disabled:hover:no-underline',
        props.mobile && 'h-5 text-sm leading-5'
      )}
      onClick={props.onClick}
    >
      {props.children}
      <Show when={props.trailingArrow}>
        <ArrowRight aria-hidden="true" class="size-3.5 shrink-0" />
      </Show>
    </Button>
  );
}

/**
 * The last row of the selector card: where the saved default stands for this
 * conversation, and the one or two actions that make sense from there.
 */
export function ModelSelectorDefaultFooter(props: {
  defaults: SelectorDefaultsState;
  mobile?: boolean;
}) {
  const setDefault = () =>
    fireAndForget(
      Promise.resolve(props.defaults.onSetDefault()),
      'agents.model-selector.default'
    );
  const summary = () =>
    props.defaults.mode === 'code'
      ? t('agentControls.defaultInviteCode')
      : t('agentControls.defaultInviteChat');
  return (
    <div
      role="group"
      aria-label={t('agentControls.defaultGroup')}
      class={cn(
        'flex items-center justify-between gap-3 text-ink-extra-muted',
        props.mobile ? 'min-h-11 px-2.5 text-sm' : 'min-h-7 px-1.5 text-xs'
      )}
    >
      <Switch>
        <Match when={props.defaults.status === 'unset'}>
          <span class="min-w-0 truncate">{summary()}</span>
          <FooterLink mobile={props.mobile} onClick={setDefault}>
            {t('agentControls.setAsDefault')}
          </FooterLink>
        </Match>
        <Match when={props.defaults.status === 'current'}>
          <span class="min-w-0 truncate">{t('agentControls.yourDefault')}</span>
          <FooterLink
            mobile={props.mobile}
            trailingArrow
            onClick={props.defaults.onOpenSettings}
          >
            {t('agentControls.changeDefault')}
          </FooterLink>
        </Match>
        <Match when={props.defaults.status === 'swapped'}>
          <span class="min-w-0 truncate">
            {t('agentControls.defaultIs', { name: props.defaults.label ?? '' })}
          </span>
          <span class="flex shrink-0 items-center gap-3">
            <FooterLink
              mobile={props.mobile}
              onClick={props.defaults.onUseDefault}
            >
              {t('agentControls.useDefault')}
            </FooterLink>
            <FooterLink mobile={props.mobile} onClick={setDefault}>
              {t('agentControls.setAsDefault')}
            </FooterLink>
          </span>
        </Match>
        <Match when={props.defaults.status === 'unavailable'}>
          <span class="min-w-0 py-1">{props.defaults.notice}</span>
          <Show
            when={props.defaults.needsPlan}
            fallback={
              <FooterLink
                mobile={props.mobile}
                trailingArrow
                onClick={props.defaults.onOpenSettings}
              >
                {t('agentControls.changeDefault')}
              </FooterLink>
            }
          >
            <FooterLink
              mobile={props.mobile}
              onClick={props.defaults.onUpgrade}
            >
              {t('agentControls.upgrade')}
            </FooterLink>
          </Show>
        </Match>
      </Switch>
    </div>
  );
}
