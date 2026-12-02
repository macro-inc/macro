import '@fontsource-variable/inter';
import '@app/index.css';
import { ListHeader } from '@app/components/view-shell/ListHeader';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import ShareIcon from '@icon/system/regular/share-network.svg';
import { Button } from '@ui';
import { ButtonGroup } from '@ui/components/ButtonGroup';
import { cn } from '@ui/utils/classname';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { RecordVisibilityFilter } from '../components/record-visibility-filter';

const COLLAPSE_ORDER = [
  'options',
  'shareLabel',
  'visibilityLabel',
  'visibility',
  'title',
] as const;

/**
 * A real `ListHeader` laid out like the Companies header, `?width=<px>` wide,
 * making room with `createLabelCollapse` as it does: wrappers that hide a
 * group, and controls that drop their label. `&share` adds a Share button
 * that draws its tooltip only when it shows its icon alone, so it is a new
 * element in each state, as any Button whose tooltip comes and goes is.
 */
function Fixture() {
  const params = new URLSearchParams(location.search);
  const width = Number(params.get('width'));
  const [actions, setActions] = createSignal<HTMLDivElement>();
  const collapsed = createLabelCollapse(actions, () => COLLAPSE_ORDER, {
    watchContent: true,
  });
  const [archived, setArchived] = createSignal(false);
  return (
    <div class="min-h-screen bg-page p-8 text-ink">
      <div
        data-testid="header"
        class="rounded-xl bg-panel"
        style={{ width: `${width}px` }}
      >
        <ListHeader
          actionsRef={setActions}
          title={
            <h1
              class={cn('text-sm font-medium', collapsed('title') && 'hidden')}
            >
              Companies
            </h1>
          }
        >
          <div class={cn('contents', collapsed('options') && 'hidden')}>
            <HeaderActionGroup label="View options" size="md">
              <ButtonGroup.Button variant="ghost">Sort</ButtonGroup.Button>
              <ButtonGroup.Button variant="ghost">Group</ButtonGroup.Button>
              <ButtonGroup.Button variant="ghost">Display</ButtonGroup.Button>
            </HeaderActionGroup>
          </div>
          <Show when={params.has('share')}>
            <Button
              variant="secondary"
              size={collapsed('shareLabel') ? 'icon-md' : 'md'}
              aria-label="Share"
              tooltip={collapsed('shareLabel') ? 'Share' : undefined}
            >
              <ShareIcon class="size-4" />
              <Show when={!collapsed('shareLabel')}>Share</Show>
            </Button>
          </Show>
          <div class={cn('contents', collapsed('visibility') && 'hidden')}>
            <RecordVisibilityFilter
              size="md"
              archived={archived()}
              onChange={setArchived}
              iconOnly={collapsed('visibilityLabel')}
            />
          </div>
          <Button variant="secondary">New</Button>
          <Button variant="secondary">Search</Button>
        </ListHeader>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
