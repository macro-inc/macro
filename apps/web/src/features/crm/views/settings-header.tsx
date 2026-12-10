import { ViewSidebar } from '@app/components/view-shell';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import { Button } from '@ui';
import type { JSX } from 'solid-js';

/**
 * The CRM settings pane's header. On touch the detail frame reserves no top
 * inset when no top bar floats in it, so the header clears the status bar
 * itself, as the floating top bar does.
 */
export function CrmSettingsHeader(props: {
  navigation: JSX.Element;
  onClose: () => void;
}) {
  return (
    <div class="flex h-12 min-w-0 shrink-0 items-center gap-3 px-4 touch:h-auto touch:min-h-12 touch:pt-[calc(var(--safe-top,0px)+0.5rem)] touch:pb-2">
      {props.navigation}
      <Button
        aria-label="Close settings"
        tooltip="Close settings"
        variant="ghost"
        size="icon-sm"
        onClick={() => props.onClose()}
      >
        <ArrowLeftIcon class="size-4" />
      </Button>
      <ViewSidebar.Title caret={false} class="h-7 flex-1">
        Settings
      </ViewSidebar.Title>
    </div>
  );
}
