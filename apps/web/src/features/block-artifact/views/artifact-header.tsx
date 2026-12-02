import { t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
import { BlockToolbar } from '@components/app/block-toolbar';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import {
  BlockItemSplitLabel,
  SplitPermissionsBadge,
} from '@components/app/split-layout/components/SplitLabel';
import { useBlockId } from '@core/block';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import ChevronDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import PresentationIcon from '@icon/system/regular/presentation.svg';
import { Dropdown } from '@ui';
import { For, Show } from 'solid-js';
import type { ArtifactPresentation } from '../primitives/create-artifact-presentation';
import {
  type ArtifactHeaderProps,
  useArtifactHeaderTools,
} from './shared/artifact-header-parts';

function Picker<T extends string>(props: {
  label: string;
  value: T;
  current: string;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <Dropdown>
      <Dropdown.Trigger
        variant="secondary"
        aria-label={props.label}
        class="flex max-w-56 items-center gap-1 py-1 pl-2 pr-1"
      >
        <span class="truncate">{props.current}</span>
        <ChevronDownIcon class="size-4 shrink-0 text-ink-extra-muted" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-48 max-w-80">
        <Dropdown.RadioGroup
          aria-label={props.label}
          value={props.value}
          onChange={(value) => props.onChange(value as T)}
        >
          <For each={props.options}>
            {(option) => (
              <Dropdown.RadioItem value={option.value}>
                <span class="flex-1 truncate">{option.label}</span>
                <Dropdown.ItemIndicator>
                  <CheckIcon class="size-3.5 text-accent" />
                </Dropdown.ItemIndicator>
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * The artifact block's header on desktop: version and scene pickers,
 * Present, Share.
 */
export function ArtifactHeader(
  props: ArtifactHeaderProps & { presentation: ArtifactPresentation }
) {
  const blockId = useBlockId();
  const name = useBlockDocumentName();
  const tools = useArtifactHeaderTools(props);

  // Present is a desktop control; the touch header has none.
  const present: BlockTool = {
    label: () => t('artifacts.present'),
    icon: PresentationIcon,
    action: props.presentation.present,
    condition: props.presentation.available,
  };

  const versionValue = () => String(tools.shownVersion() ?? '');
  const sceneValue = () => props.selection.scene() ?? '';

  return (
    <>
      <SplitHeaderLeft>
        <BlockItemSplitLabel />
      </SplitHeaderLeft>

      <SplitHeaderRight>
        <SplitPermissionsBadge />
        <Show when={tools.sceneOptions().length > 0}>
          <Picker
            label={t('artifacts.scene')}
            value={sceneValue()}
            current={
              tools
                .sceneOptions()
                .find((option) => (option.id ?? '') === sceneValue())?.label ??
              ''
            }
            options={tools.sceneOptions().map((option) => ({
              value: option.id ?? '',
              label: option.label,
            }))}
            onChange={(value) =>
              props.selection.showScene(value === '' ? undefined : value)
            }
          />
        </Show>
        <Show when={tools.versionOptions().length > 1}>
          <Picker
            label={t('artifacts.versions')}
            value={versionValue()}
            current={t('artifacts.version', {
              number: tools.shownVersion() ?? 0,
            })}
            options={tools.versionOptions().map((option) => ({
              value: String(option.number),
              label: option.label,
            }))}
            onChange={(value) => {
              const number = Number(value);
              const latest = tools.versionOptions()[0]?.number;
              props.selection.showVersion(
                number === latest ? undefined : number
              );
            }}
          />
        </Show>
      </SplitHeaderRight>

      <BlockToolbar
        tools={[present]}
        trailing={<ShareTrigger onClick={tools.openShare} />}
        menuTools={[present, tools.actions.share]}
        ops={tools.ops()}
        id={blockId}
        itemType="document"
        name={name() ?? ''}
      />
    </>
  );
}
