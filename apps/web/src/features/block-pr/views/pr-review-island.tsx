import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import File from '@icon/system/regular/file.svg';
import * as Popover from '@kobalte/core/popover';
import { DropdownSearchInput } from '@property/editors/selectors/PropertyOptionSelector';
import { Button, ToggleSwitch } from '@ui';
import { Show } from 'solid-js';
import { createStore } from 'solid-js/store';
import { usePrPage } from '../context/pr-page-context';
import { prDiffTooLarge } from '../primitives/pr-diff-state';
import { prReviewIslandVisible } from '../primitives/pr-page-state';
import { PrFileList } from './shared/pr-details';
import {
  PrFileNavigation,
  usePrFileSelection,
} from './shared/pr-file-navigation';
import { PrFinishReviewPopover } from './shared/pr-review';

/** Desktop owns the island; the mobile view composes its own FloatRegion. */
export function PrReviewIsland(props: { insetRight?: number }) {
  const { page, actions } = usePrPage();
  const { model, review, layout } = useChanges();
  const [picker, setPicker] = createStore({
    query: '',
    unviewed: false,
    open: false,
  });
  const position = () =>
    Math.max(
      0,
      model.files().findIndex((file) => file.path === review.active())
    ) + 1;
  const hasViewed = () =>
    page()?.viewedFiles !== undefined && actions.markViewed.available();
  const openFile = usePrFileSelection();
  return (
    <Show
      when={
        !prDiffTooLarge(model.changeset()) &&
        prReviewIslandVisible(layout.changesVisible(), model.files().length)
      }
    >
      <div
        class="pointer-events-none absolute inset-x-0 bottom-4 flex justify-center px-3"
        style={{ right: `${props.insetRight ?? 0}px` }}
      >
        <div class="menu-surface pointer-events-auto flex items-center gap-1 rounded-full p-1">
          <PrFileNavigation
            trigger={
              <Popover.Root
                open={picker.open}
                onOpenChange={(open) => setPicker('open', open)}
                placement="top"
              >
                <Popover.Trigger
                  as={Button}
                  size="sm"
                  variant="ghost"
                  aria-label={t('prPage.filePositionLabel', {
                    count: position(),
                    total: model.files().length,
                  })}
                >
                  <File class="size-4" aria-hidden="true" />
                  {t('prPage.filePosition', {
                    count: position(),
                    total: model.files().length,
                  })}
                </Popover.Trigger>
                <Popover.Portal>
                  <Popover.Content
                    class="menu-surface z-modal flex max-h-96 w-80 max-w-[90vw] flex-col overflow-hidden rounded-xl text-sm"
                    aria-label={t('prPage.fileList')}
                  >
                    <label class="block shrink-0">
                      <span class="sr-only">{t('prPage.searchFiles')}</span>
                      <DropdownSearchInput
                        inputType="search"
                        placeholder={t('prPage.searchFiles')}
                        value={picker.query}
                        onInput={(value) => setPicker('query', value)}
                      />
                    </label>
                    <Show when={hasViewed()}>
                      <ToggleSwitch
                        size="sm"
                        class="mx-2 mt-2"
                        label={t('prPage.unviewed')}
                        checked={picker.unviewed}
                        onChange={(value) => setPicker('unviewed', value)}
                      />
                    </Show>
                    <ScrollArea.Root>
                      <ScrollArea.Viewport class="p-2">
                        <Show when={page()}>
                          {(current) => (
                            <PrFileList
                              page={current()}
                              showDuplicatePaths
                              filter={(path) =>
                                path
                                  .toLowerCase()
                                  .includes(
                                    picker.query.trim().toLowerCase()
                                  ) &&
                                (!hasViewed() ||
                                  !picker.unviewed ||
                                  !current().viewedFiles?.includes(path))
                              }
                              onFile={(path) => {
                                openFile(path);
                                setPicker('open', false);
                              }}
                            />
                          )}
                        </Show>
                      </ScrollArea.Viewport>
                      <ScrollArea.Scrollbar />
                    </ScrollArea.Root>
                  </Popover.Content>
                </Popover.Portal>
              </Popover.Root>
            }
          />
          <PrFinishReviewPopover />
        </div>
      </div>
    </Show>
  );
}
