import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import Copy from '@icon/system/regular/copy.svg';
import * as Popover from '@kobalte/core/popover';
import { CopyButton, CopyFeedback } from '@ui';
import { createCopyState } from '@ui/utils/create-copy-state';
import { For, Match, Switch } from 'solid-js';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { PrBranchPill } from './pr-header';

function usePrBranchCopy() {
  const { context } = useChanges();
  const flow = useFlow();
  return async (name: string) => {
    const copied = await flow.task('pr.copy-branch', () =>
      context.host.copyText(name)
    );
    if (!copied) context.host.notify(t('prPage.copyFailed'), 'failure');
    return copied;
  };
}

export function PrBranchNames(props: { page: PrPageReadModel }) {
  const copyBranch = usePrBranchCopy();
  const branches = () =>
    [
      { label: t('prPage.headBranch'), name: props.page.headBranch },
      { label: t('prPage.baseBranch'), name: props.page.baseBranch },
    ].filter((branch) => branch.name);
  return (
    <div class="flex flex-col gap-3 p-3">
      <For each={branches()}>
        {(branch) => (
          <div class="flex min-w-0 flex-col gap-1">
            <span class="text-xs text-ink-muted">{branch.label}</span>
            <div class="flex min-w-0 items-center gap-3">
              <span class="min-w-0 flex-1 break-all font-mono text-sm">
                {branch.name}
              </span>
              <CopyButton
                variant="ghost"
                size="icon-sm"
                aria-label={t('prPage.copyBranch')}
                icon={<Copy class="size-4" />}
                onClick={() => copyBranch(branch.name ?? '')}
              />
            </div>
          </div>
        )}
      </For>
    </div>
  );
}

export function PrBranchCopyPill(props: { page: PrPageReadModel }) {
  const copyBranch = usePrBranchCopy();
  const { copied, copy } = createCopyState();
  return (
    <PrBranchPill
      page={props.page}
      onClick={() =>
        fireAndForget(
          copy(() => copyBranch(props.page.headBranch ?? '')),
          'pr-copy-branch'
        )
      }
      trailing={
        <CopyFeedback copied={copied()}>
          <Copy class="size-3.5 shrink-0" />
        </CopyFeedback>
      }
    />
  );
}
export function PrBranchPopover(props: { page: PrPageReadModel }) {
  return (
    <Switch>
      <Match when={props.page.baseIsDefault}>
        <PrBranchCopyPill page={props.page} />
      </Match>
      <Match when={!props.page.baseIsDefault}>
        <Popover.Root placement="bottom-start">
          <Popover.Trigger
            as={PrBranchPill}
            page={props.page}
            trailing={<Copy class="size-3.5 shrink-0" />}
          />
          <Popover.Portal>
            <Popover.Content
              class="menu-surface z-modal min-w-64 max-w-[min(480px,90vw)] rounded-xl"
              aria-label={t('prPage.branch')}
            >
              <PrBranchNames page={props.page} />
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      </Match>
    </Switch>
  );
}
