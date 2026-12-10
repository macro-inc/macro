import '../../../src/index.css';
import { DEFAULT_DARK_THEME } from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { trackInputModality } from '@core/mobile/inputModality';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  Button,
  ButtonGroup,
  badgeTriggerClasses,
  Dropdown,
  InputGroup,
  Tooltip,
} from '@ui';
import { render } from 'solid-js/web';

function Fixture() {
  return (
    <div class="flex flex-col items-start gap-6 p-8">
      {/* Split pill with divider (ProjectLinkPill pattern) */}
      <ButtonGroup
        variant="secondary"
        finish="raised"
        size="xs"
        class="border-0"
      >
        <ButtonGroup.Button>Open project</ButtonGroup.Button>
        <ButtonGroup.Divider />
        <ButtonGroup.Button size="icon-xs" aria-label="Change project">
          v
        </ButtonGroup.Button>
      </ButtonGroup>

      {/* Wrapper div with tooltipped segments (ShareTrigger pattern) */}
      <ButtonGroup
        variant="secondary"
        finish="raised"
        size="sm"
        class="border-0"
      >
        <div class="flex items-stretch">
          <ButtonGroup.Button variant="ghost" tooltip="Share task">
            Share
          </ButtonGroup.Button>
          <ButtonGroup.Button
            variant="ghost"
            size="icon-sm"
            aria-label="Copy Share Link"
            tooltip="Copy Share Link"
          >
            L
          </ButtonGroup.Button>
        </div>
      </ButtonGroup>

      {/* Sole icon button with tooltip (Details header island pattern) */}
      <ButtonGroup
        variant="secondary"
        finish="raised"
        size="sm"
        class="border-0"
      >
        <ButtonGroup.Button
          variant="ghost"
          size="icon-sm"
          aria-label="Show details"
          tooltip="Show Side Panel"
        >
          D
        </ButtonGroup.Button>
      </ButtonGroup>

      {/* Trailing Dropdown trigger (Dropdown.Content adds a .hidden sibling) */}
      <ButtonGroup
        variant="secondary"
        finish="raised"
        size="sm"
        class="border-0"
      >
        <ButtonGroup.Button variant="ghost">Add slide</ButtonGroup.Button>
        <ButtonGroup.Divider />
        <Dropdown>
          <Dropdown.Trigger
            as={ButtonGroup.Button}
            variant="ghost"
            size="icon-sm"
            aria-label="Slide options"
          >
            v
          </Dropdown.Trigger>
          <Dropdown.Content>
            <Dropdown.Item>Blank</Dropdown.Item>
          </Dropdown.Content>
        </Dropdown>
      </ButtonGroup>

      {/* Single-segment Tooltip wrapper inside a multi-segment group (PrDetail pattern) */}
      <ButtonGroup
        variant="secondary"
        finish="raised"
        size="sm"
        class="border-0"
      >
        <Tooltip label="Share pull request">
          <ButtonGroup.Button variant="ghost">Share PR</ButtonGroup.Button>
        </Tooltip>
        <ButtonGroup.Button variant="ghost" size="icon-sm" aria-label="Copy PR">
          L
        </ButtonGroup.Button>
      </ButtonGroup>

      {/* InputGroup inside ButtonGroup keeps its inner edge square */}
      <ButtonGroup variant="secondary" size="sm">
        <InputGroup data-testid="grouped-input">
          <InputGroup.Input aria-label="Amount" value="30" />
        </InputGroup>
        <ButtonGroup.Divider />
        <ButtonGroup.Button variant="ghost">Minutes</ButtonGroup.Button>
      </ButtonGroup>

      {/* Three-segment group so middle stays square */}
      <ButtonGroup variant="secondary" size="sm">
        <ButtonGroup.Button>First</ButtonGroup.Button>
        <ButtonGroup.Button>Middle</ButtonGroup.Button>
        <ButtonGroup.Button>Last</ButtonGroup.Button>
      </ButtonGroup>

      {/* Custom border-radius group */}
      <ButtonGroup variant="secondary" size="sm" class="rounded-lg">
        <ButtonGroup.Button>Rounded left</ButtonGroup.Button>
        <ButtonGroup.Button>Rounded right</ButtonGroup.Button>
      </ButtonGroup>

      {/* Vertical group */}
      <ButtonGroup variant="secondary" size="sm" orientation="vertical">
        <ButtonGroup.Button>Top</ButtonGroup.Button>
        <ButtonGroup.Button>Bottom</ButtonGroup.Button>
      </ButtonGroup>

      {/* Standalone Buttons and badge triggers for modality gating */}
      <div class="flex flex-wrap items-center gap-3">
        <Button variant="primary">Standalone primary</Button>
        <Button variant="secondary">Standalone secondary</Button>
        <Button variant="ghost">Standalone ghost</Button>
        <Button variant="outline">Standalone outline</Button>
        <Button variant="danger">Standalone danger</Button>
        <Button variant="value">Standalone value</Button>
        <Button variant="row" class="keyboard:focus-visible:outline-none">
          Row without outline
        </Button>
        <Button
          variant="ghost"
          size="icon-lg"
          aria-label="Accent outline override"
          class="keyboard:focus-visible:outline-2 keyboard:focus-visible:outline-accent"
        >
          A
        </Button>
        <span data-testid="accent-swatch" class="text-accent" />
        <button
          type="button"
          class={badgeTriggerClasses({ variant: 'secondary', size: 'xs' })}
        >
          Property pill trigger
        </button>
        <button
          type="button"
          class={badgeTriggerClasses({ variant: 'violet', size: 'xs' })}
        >
          Violet badge trigger
        </button>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  trackInputModality();
  applyTheme(
    new URLSearchParams(location.search).get('theme') ?? DEFAULT_DARK_THEME
  );
  render(() => <Fixture />, root);
}
