import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import { fireAndForget } from '@core/util/fireAndForget';
import Copy from '@icon/system/regular/copy.svg';
import { CopyFeedback } from '@ui';
import { createCopyState } from '@ui/utils/create-copy-state';
import { For, Show } from 'solid-js';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import { usePrBranchCopy } from '../shared/pr-branch';

export function PrBranchSheetContent(props: { page: PrPageReadModel }) {
  const copyBranch = usePrBranchCopy();
  const branches = () => [
    { label: t('prPage.headBranch'), name: props.page.headBranch },
    { label: t('prPage.baseBranch'), name: props.page.baseBranch },
  ];
  return (
    <>
      <MobileDrawer.Handle class="pt-4 pb-6" />
      <MobileDrawer.Title class="px-6 pb-4 text-base font-semibold">
        {t('prPage.branch')}
      </MobileDrawer.Title>
      <ScrollArea.Root class="flex-auto">
        <ScrollArea.Viewport as={MobileDrawer.ScrollBody} class="gap-4">
          <For each={branches()}>
            {(branch) => (
              <Show when={branch.name}>
                {(name) => {
                  const { copied, copy } = createCopyState();
                  return (
                    <MobileDrawer.Section>
                      <MobileDrawer.Item
                        onClick={() =>
                          fireAndForget(
                            copy(() => copyBranch(name())),
                            'pr-copy-branch'
                          )
                        }
                      >
                        <div class="flex min-w-0 flex-1 flex-col gap-1">
                          <span class="text-xs text-ink-muted">
                            {branch.label}
                          </span>
                          <span class="min-w-0 break-all font-mono text-sm">
                            {name()}
                          </span>
                        </div>
                        <CopyFeedback copied={copied()}>
                          <Copy class="size-6 shrink-0" />
                        </CopyFeedback>
                      </MobileDrawer.Item>
                    </MobileDrawer.Section>
                  );
                }}
              </Show>
            )}
          </For>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
    </>
  );
}
