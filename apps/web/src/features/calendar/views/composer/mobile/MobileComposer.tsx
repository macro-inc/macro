import { t } from '@app/lib/i18n';
import { SheetFooter } from '@components/app/mobile/SheetFooter';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import LocationIcon from '@icon/system/regular/map-pin.svg';
import TextIcon from '@icon/system/regular/text-align-left.svg';
import { Button } from '@ui';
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
import type { ComposerOptionalField } from '../../../primitives/create-composer-optional-fields';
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
  onCancel?: () => void;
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
  const optionalField = (field: ComposerOptionalField) => (
    <SheetRow
      icon={
        // On the first line's height, as the text may wrap onto more lines.
        <span class="flex h-8 items-center touch:h-9">
          {field === 'description' ? (
            <TextIcon class="size-4" />
          ) : (
            <LocationIcon class="size-4" />
          )}
        </span>
      }
      class="items-start py-1.5"
    >
      <ComposerTextRow field={field} resolveAppLink={props.resolveAppLink} />
    </SheetRow>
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
        <div class="min-w-0 flex-1" />
        <Show when={props.onCancel}>
          {(cancel) => (
            <Button type="button" variant="ghost" size="lg" onClick={cancel()}>
              {t('common.cancel')}
            </Button>
          )}
        </Show>
        <div class="min-w-0">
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
          <SheetGroup>{optionalField('description')}</SheetGroup>
          <PhoneGuestsGroup />
        </Show>
        <Show when={!model.isOutOfOffice()}>
          <SheetGroup>
            <MobileComposerConference />
          </SheetGroup>
        </Show>
        <SheetGroup>
          <Switch>
            <Match when={!model.isOutOfOffice()}>
              {optionalField('location')}
            </Match>
            <Match when={model.isOutOfOffice()}>
              <MobileComposerDecline />
              <Show when={model.showsDeclineMessage()}>
                <SheetRow class="py-2">
                  <ComposerDeclineMessage />
                </SheetRow>
              </Show>
            </Match>
          </Switch>
        </SheetGroup>
        <PhoneCalendarGroup />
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
    <PhoneComposerMenuRoot scrollElement={props.scrollElement}>
      <MobileComposerFields {...props} />
    </PhoneComposerMenuRoot>
  );
}
