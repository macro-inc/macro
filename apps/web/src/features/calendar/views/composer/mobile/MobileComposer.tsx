import { SheetFooter } from '@components/app/mobile/SheetFooter';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import LocationIcon from '@icon/system/regular/map-pin.svg';
import TextIcon from '@icon/system/regular/text-align-left.svg';
import {
  type Accessor,
  type ComponentProps,
  createSignal,
  type JSX,
  Match,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { ComposerSubmit } from '../../../components/composer/actions/ComposerSubmit';
import { ComposerDeclineMessage } from '../../../components/composer/parts/ComposerDeclineMessage';
import type { ComposerDescription } from '../../../components/composer/parts/ComposerDescription';
import { ComposerNotices } from '../../../components/composer/parts/ComposerNotices';
import { PhoneComposerMenuRoot } from '../../../components/composer/phone-menu/PhoneComposerMenuRoot';
import { ComposerTextRow } from '../../../components/composer/rows/ComposerTextRow';
import { PhoneCalendarGroup } from '../../../components/composer/rows/PhoneCalendarGroup';
import { PhoneDateGroup } from '../../../components/composer/rows/PhoneDateGroup';
import { PhoneGuestsGroup } from '../../../components/composer/rows/PhoneGuestsGroup';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { createComposerTitleVisibility } from '../../../primitives/create-composer-title-visibility';
import { MobileComposerCompactTitle } from './MobileComposerCompactTitle';
import { MobileComposerConference } from './MobileComposerConference';
import { MobileComposerDecline } from './MobileComposerDecline';
import { MobileComposerTitle } from './MobileComposerTitle';

export interface MobileComposerProps {
  headerMount?: HTMLElement;
  footerMount?: HTMLElement;
  scrollElement: Accessor<HTMLElement | undefined>;
  titleIcon?: JSX.Element;
  saveError?: string;
  footerLeading?: JSX.Element;
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
}

/** 2J is one flow of groups inside the host's scroller, with chrome portalled out. */
function MobileComposerFields(props: ParentProps<MobileComposerProps>) {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const [title, setTitle] = createSignal<HTMLElement>();
  const titleProgress = createComposerTitleVisibility(
    props.scrollElement,
    title
  );
  // The description wraps: its icon sits on the first line's 44px. A tap on
  // the row's icon or edge edits it too, so the whole row answers, with the
  // sheet rows' pressed fill (their pill radius at one 44px line): the
  // Button row's own state, so not the touch row press. A press inside the
  // editor moves its caret instead, and a locked description doesn't press.
  const description = () => (
    <div
      class="rounded-[22px] transition-colors duration-150 motion-reduce:transition-none"
      classList={{
        'active:not-has-[[contenteditable]:active]:bg-button-tertiary-pressed':
          !model.fieldIsDisabled('description'),
      }}
      onClick={(event) => {
        const target = event.target as Element;
        if (!event.currentTarget.contains(target)) return;
        if (target.closest('[contenteditable]')) return;
        event.currentTarget
          .querySelector<HTMLElement>('[contenteditable="true"]')
          ?.focus();
      }}
    >
      <SheetRow
        icon={
          <span class="flex h-11 items-center">
            <TextIcon class="size-4" />
          </span>
        }
        class="items-start"
      >
        <ComposerTextRow
          field="description"
          sheet
          resolveAppLink={props.resolveAppLink}
        />
      </SheetRow>
    </div>
  );
  const footer = () => (
    <SheetFooter
      scrollElement={props.scrollElement}
      keyboardVisible={virtualKeyboardVisible()}
    >
      <Show when={props.saveError}>
        {(error) => (
          <p role="alert" class="pb-2 text-sm text-failure">
            {error()}
          </p>
        )}
      </Show>
      <div class="flex items-center gap-2">
        {props.footerLeading}
        <div class="min-w-0 flex-1">
          <ComposerSubmit fullWidth />
        </div>
      </div>
    </SheetFooter>
  );
  return (
    <>
      <Show when={!menus.page() && props.headerMount}>
        {(mount) => (
          <Portal mount={mount()}>
            <MobileComposerCompactTitle progress={titleProgress()} />
          </Portal>
        )}
      </Show>
      <div
        class="flex min-w-0 flex-col gap-4 px-5 pb-1"
        style={{ display: menus.page() ? 'none' : undefined }}
      >
        <MobileComposerTitle inputRef={setTitle} icon={props.titleIcon} />
        <PhoneDateGroup scrollElement={props.scrollElement} />
        <Show when={!model.isOutOfOffice()}>
          <SheetGroup>{description()}</SheetGroup>
          <PhoneGuestsGroup />
        </Show>
        <SheetGroup>
          <Switch>
            <Match when={!model.isOutOfOffice()}>
              <MobileComposerConference />
              <ComposerTextRow
                field="location"
                sheet
                icon={<LocationIcon class="size-4" />}
              />
            </Match>
            <Match when={model.isOutOfOffice()}>
              <MobileComposerDecline />
              <Show when={model.showsDeclineMessage()}>
                <SheetRow class="py-2">
                  <ComposerDeclineMessage sheet />
                </SheetRow>
              </Show>
            </Match>
          </Switch>
          <PhoneCalendarGroup />
        </SheetGroup>
        <ComposerNotices />
        {props.children}
      </div>
      <Show when={!menus.page()}>
        <Show when={props.footerMount} fallback={footer()}>
          {(mount) => <Portal mount={mount()}>{footer()}</Portal>}
        </Show>
      </Show>
    </>
  );
}

export function MobileComposer(props: ParentProps<MobileComposerProps>) {
  return (
    <PhoneComposerMenuRoot
      scrollElement={props.scrollElement}
      headerMount={props.headerMount}
    >
      <MobileComposerFields {...props} />
    </PhoneComposerMenuRoot>
  );
}
