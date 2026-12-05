import { t } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import type { EntityData } from '@entity';
import ShareIcon from '@icon/share.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { Toolbar } from '@ui';
import { Show } from 'solid-js';

export type DriveSelectionToolbarProps = {
  selected: EntityData[];
  canTrash: boolean;
  allStarred: boolean;
  onClear: () => void;
  onMove: () => void;
  onToggleStar: () => void;
  onShare: () => void;
  onDuplicate: () => void;
  onTrash: () => void;
};

/**
 * Floating multi-select action bar built on Macro's canonical `Toolbar`
 * surface (`menu-surface`, concentric ghost buttons, hairline dividers).
 */
export function DriveSelectionToolbar(props: DriveSelectionToolbarProps) {
  return (
    <Show when={props.selected.length > 0}>
      <ScopedPortal scope="split">
        <div class="pointer-events-none absolute inset-x-0 bottom-6 z-20 flex justify-center px-3">
          <Toolbar
            size="sm"
            variant="ghost"
            class="pointer-events-auto max-w-full flex-wrap"
            aria-label={t('entityActions.selectedCount', {
              count: props.selected.length,
            })}
          >
            <span class="px-2 text-xs font-medium tabular-nums text-ink-muted select-none whitespace-nowrap">
              {t('entityActions.selectedCount', {
                count: props.selected.length,
              })}
            </span>

            <Toolbar.Divider />

            <Toolbar.Group>
              <Toolbar.Button onClick={props.onMove}>
                <FolderIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('drive.move')}</span>
              </Toolbar.Button>
              <Toolbar.Button onClick={props.onToggleStar}>
                <StarIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span>
                  {props.allStarred ? t('drive.unstar') : t('drive.star')}
                </span>
              </Toolbar.Button>
              <Toolbar.Button onClick={props.onShare}>
                <ShareIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('drive.share')}</span>
              </Toolbar.Button>
              <Toolbar.Button onClick={props.onDuplicate}>
                <CopyIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('drive.duplicate')}</span>
              </Toolbar.Button>
            </Toolbar.Group>

            <Show when={props.canTrash}>
              <Toolbar.Divider />
              <Toolbar.Button
                class="text-failure-ink hover:bg-failure/10 hover:text-failure-ink"
                onClick={props.onTrash}
              >
                <TrashIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span>{t('drive.moveToTrash')}</span>
              </Toolbar.Button>
            </Show>

            <Toolbar.Divider />

            <Toolbar.Button
              size="icon-sm"
              aria-label={t('entityActions.clearSelection')}
              tooltip={`${t('entityActions.clearSelection')} (Esc)`}
              onClick={props.onClear}
            >
              <CloseIcon class="size-3.5 shrink-0" aria-hidden="true" />
            </Toolbar.Button>
          </Toolbar>
        </div>
      </ScopedPortal>
    </Show>
  );
}
