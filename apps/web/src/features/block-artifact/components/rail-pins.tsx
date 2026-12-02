import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { enableArtifacts } from '@core/constant/featureFlags';
import AppWindow from '@icon/system/regular/app-window.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import type { ArtifactRailPin } from '@service-storage/artifacts';
import { Button } from '@ui';
import { type Accessor, For, Show } from 'solid-js';
import { useArtifactPins } from '../queries/pins';

/** The person's pins while artifacts are on for them; empty otherwise. */
export function useRailArtifactPins(): Accessor<ArtifactRailPin[]> {
  const flag = useFeatureFlag(enableArtifacts);
  const pins = useArtifactPins(() => flag().enabled);
  return () => (flag().enabled && pins.isSuccess ? pins.data : []);
}

/** Whether artifacts, and so the team gallery, are on for the person. */
export function useArtifactGalleryEntry(): Accessor<boolean> {
  const flag = useFeatureFlag(enableArtifacts);
  return () => flag().enabled;
}

/** Open the team gallery, as the rail opens one of Macro's apps. */
export function useOpenArtifactGallery() {
  const layout = useSplitLayout();
  return (shiftKey = false) => {
    layout.openWithSplit(
      { type: 'component', id: 'artifact-gallery' },
      { preferNewSplit: shiftKey, referredFrom: 'sidebar' }
    );
    globalSplitManager()?.returnFocus();
  };
}

/**
 * Open a pinned artifact full screen, as the rail opens one of Macro's apps:
 * in the focused split, or a new one with Shift.
 */
export function useOpenRailArtifact() {
  const layout = useSplitLayout();
  return (documentId: string, shiftKey = false) => {
    layout.openWithSplit(
      { type: 'artifact', id: documentId },
      { preferNewSplit: shiftKey, referredFrom: 'sidebar' }
    );
    globalSplitManager()?.returnFocus();
  };
}

/** The first letter of a name, for a pin's button. */
function initial(name: string): string {
  return [...name.trim()][0]?.toUpperCase() ?? '';
}

/**
 * The team gallery and pinned artifacts on the desktop rail, under Macro's
 * own apps: one button each, with the name in its tooltip.
 */
export function RailArtifactPins(props: {
  pins: ArtifactRailPin[];
  /** Artifacts are on: the gallery's button shows. */
  gallery: boolean;
}) {
  const open = useOpenRailArtifact();
  const openGallery = useOpenArtifactGallery();
  return (
    <Show when={props.gallery || props.pins.length > 0}>
      <ul
        class="flex flex-col items-center gap-1 border-t border-edge-muted pt-2"
        data-sidebar-next-pins=""
      >
        <Show when={props.gallery}>
          <li class="flex">
            <Button
              type="button"
              variant="ghost"
              size="icon-md"
              class="size-10 shrink-0 cursor-default rounded-xl text-ink-muted"
              aria-label={t('artifacts.gallery')}
              tooltip={{ content: t('artifacts.gallery'), placement: 'right' }}
              draggable={false}
              data-sidebar-next-item="artifact-gallery"
              onClick={(event: MouseEvent) => openGallery(event.shiftKey)}
            >
              <SquaresFour class="size-5" />
            </Button>
          </li>
        </Show>
        <For each={props.pins}>
          {(pin) => (
            <li class="flex">
              <Button
                type="button"
                variant="ghost"
                size="icon-md"
                class="size-10 shrink-0 cursor-default rounded-xl text-sm font-semibold text-ink-muted"
                aria-label={t('artifacts.embedOpen', { name: pin.name })}
                tooltip={{ content: pin.name, placement: 'right' }}
                draggable={false}
                data-sidebar-next-item={`artifact-${pin.documentId}`}
                onClick={(event: MouseEvent) =>
                  open(pin.documentId, event.shiftKey)
                }
              >
                <Show
                  when={initial(pin.name)}
                  fallback={<AppWindow class="size-5" />}
                >
                  {(letter) => <span aria-hidden="true">{letter()}</span>}
                </Show>
              </Button>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}

export { AppWindow as RailArtifactIcon, SquaresFour as ArtifactGalleryIcon };
