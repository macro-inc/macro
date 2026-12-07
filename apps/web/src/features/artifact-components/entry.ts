/**
 * The artifact components bundle: `<script src="/__macro/components/1.js">`
 * on an artifact page defines every `macro-*` element. Built by
 * `scripts/artifact-components/build.ts`.
 */
import stylesheet from 'virtual:artifact-components-stylesheet';
import { defineActionsElements } from './elements/actions';
import { defineBadge, defineButton } from './elements/button';
import { defineDialog } from './elements/dialog';
import { defineDisplayElements } from './elements/display';
import { defineFieldsElements } from './elements/fields';
import { defineMenu } from './elements/menu';
import { definePickersElements } from './elements/pickers';
import { defineSelect } from './elements/select';
import { defineSwitch } from './elements/switch';
import { defineTooltip } from './elements/tooltip';
import { setStylesheet } from './primitives/page';

setStylesheet(stylesheet);
defineButton();
defineBadge();
defineSwitch();
defineTooltip();
defineSelect();
defineMenu();
defineDialog();
defineActionsElements();
defineDisplayElements();
defineFieldsElements();
definePickersElements();
