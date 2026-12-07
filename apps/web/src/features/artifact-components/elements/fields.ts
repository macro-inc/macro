import { defineApiKeyInput } from './api-key-input';
import { defineCheckbox } from './checkbox';
import { defineInput } from './input';
import { defineInputGroup } from './input-group';
import { defineNumberUnitInput } from './number-unit-input';
import { defineRadioGroup } from './radio-group';
import { defineSecretInput } from './secret-input';
import { defineSlider } from './slider';
import { defineTextField } from './text-field';

/** Defines the fields elements. */
export function defineFieldsElements() {
  defineInput();
  defineTextField();
  defineInputGroup();
  defineSecretInput();
  defineApiKeyInput();
  defineCheckbox();
  defineRadioGroup();
  defineSlider();
  defineNumberUnitInput();
}
