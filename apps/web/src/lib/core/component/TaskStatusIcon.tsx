import { t } from '@app/lib/i18n';
import { HoverCard } from '@core/component/HoverCard';
import BlockedMark from '@icon/system/fill/task-blocked-badge-fill.svg';
import StatusCanceled from '@icon/system/fill/task-canceled-fill.svg';
import StatusDone from '@icon/system/fill/task-completed-fill.svg';
import StatusCreated from '@icon/system/regular/task-created.svg';
import StatusInProgress from '@icon/system/regular/task-in-progress.svg';
import StatusInReview from '@icon/system/regular/task-in-review.svg';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { cn } from '@ui/utils/classname';
import {
  type Component,
  createSignal,
  type JSX,
  Match,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { EntityIconProps } from './EntityIcon';
import { ICON_SIZE_CLASSES } from './entity-icon-sizes';

const STATUS_ICONS: Record<
  string,
  {
    icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
    label: () => string;
    color: string;
  }
> = {
  [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED]: {
    icon: StatusCreated,
    label: () => t('entityActions.taskStatusNotStarted'),
    color: 'text-task-status-not-started',
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]: {
    icon: StatusInProgress,
    label: () => t('entityActions.taskStatusInProgress'),
    color: 'text-task-status-in-progress',
  },
  [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW]: {
    icon: StatusInReview,
    label: () => t('entityActions.taskStatusInReview'),
    color: 'text-task-status-in-review',
  },
  [PROPERTY_OPTION_IDS.STATUS.COMPLETED]: {
    icon: StatusDone,
    label: () => t('entityActions.taskStatusCompleted'),
    color: 'text-task-status-completed',
  },
  [PROPERTY_OPTION_IDS.STATUS.CANCELED]: {
    icon: StatusCanceled,
    label: () => t('entityActions.taskStatusCanceled'),
    color: 'text-task-status-canceled',
  },
};

/** Task identity reflects its live status, including lightweight preview seeds. */
export function TaskStatusIcon(
  props: Omit<EntityIconProps, 'targetType' | 'shared'> & {
    statusId?: string;
    completed?: boolean;
    blocked?: boolean;
    /** The status slot size when rendering a badge. */
    badgeSize?: 10 | 12 | 16;
    /** Supplied preview content, mounted only while hovering a blocked status. */
    badgeHover?: Component;
    /** Hide the glyph from assistive technology when its caller supplies the label. */
    decorative?: boolean;
  }
) {
  const statusId = () => {
    const id = props.statusId;
    if (id && Object.hasOwn(STATUS_ICONS, id)) return id;
    return props.completed
      ? PROPERTY_OPTION_IDS.STATUS.COMPLETED
      : PROPERTY_OPTION_IDS.STATUS.NOT_STARTED;
  };
  const status = () => STATUS_ICONS[statusId()];
  const showBadge = () =>
    props.blocked &&
    statusId() !== PROPERTY_OPTION_IDS.STATUS.COMPLETED &&
    statusId() !== PROPERTY_OPTION_IDS.STATUS.CANCELED;
  const badge = () => {
    if (props.badgeSize === 12) return { mark: 7, box: 9 };
    if (props.badgeSize === 10) return { mark: 6, box: 8 };
    return { mark: 8, box: 11 };
  };
  const [hoverOpen, setHoverOpen] = createSignal(false);

  const icon = () => (
    <span
      role="img"
      aria-label={
        showBadge()
          ? t('entityActions.taskBlockedStatusIconLabel', {
              status: status().label(),
              blocked: t('entityActions.taskBlocked'),
            })
          : t('entityActions.taskStatusIconLabel', { status: status().label() })
      }
      aria-hidden={props.decorative || undefined}
      class={cn(
        ICON_SIZE_CLASSES[props.size ?? 'xs'],
        props.theme === 'monochrome' ? 'text-current' : status().color,
        props.useBackground && 'bg-task/20 p-[20%]',
        showBadge() && 'relative overflow-visible',
        props.class
      )}
    >
      <Dynamic
        component={status().icon}
        class="size-full"
        style={
          showBadge()
            ? {
                'mask-image': `radial-gradient(circle at calc(100% - ${badge().box / 2 - 2}px) calc(100% - ${badge().box / 2 - 2}px), transparent ${badge().box / 2}px, black ${badge().box / 2}px)`,
              }
            : undefined
        }
        stroke-width={props.weight === 'bold' ? '2.3' : '2'}
      />
      <Switch>
        <Match when={showBadge()}>
          <span
            class="absolute -right-0.5 -bottom-0.5 flex items-center justify-center"
            style={{ width: `${badge().box}px`, height: `${badge().box}px` }}
          >
            <BlockedMark
              aria-hidden="true"
              class="text-red"
              style={{
                width: `${badge().mark}px`,
                height: `${badge().mark}px`,
              }}
            />
          </span>
        </Match>
      </Switch>
    </span>
  );

  return (
    <Switch>
      <Match when={showBadge() && !!props.badgeHover}>
        <HoverCard
          trigger={icon()}
          content={
            <Switch>
              <Match when={hoverOpen() && props.badgeHover}>
                {(BadgeHover) => <Dynamic component={BadgeHover()} />}
              </Match>
            </Switch>
          }
          onOpenChange={setHoverOpen}
          triggerTabIndex={-1}
          isolateClicks
        />
      </Match>
      <Match when={true}>{icon()}</Match>
    </Switch>
  );
}
