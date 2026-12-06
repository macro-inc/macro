import { isCatalogConflict } from '@queries/properties/catalog/errors';
import { isPropertyNameReserved } from '@queries/properties/definitions';
import { builtInNameMessage, ERROR_MESSAGES } from './errorHandling';

/** What a create form says when the server refuses a new property. */
export function createPropertyErrorMessage(
  error: unknown,
  name: string
): string {
  if (isPropertyNameReserved(error)) return builtInNameMessage(name);
  if (isCatalogConflict(error, 'NAME_TAKEN'))
    return ERROR_MESSAGES.PROPERTY_NAME_TAKEN;
  if (isCatalogConflict(error, 'OPTION_VALUE_TAKEN'))
    return ERROR_MESSAGES.VALIDATION_DUPLICATE;
  return ERROR_MESSAGES.PROPERTY_CREATE;
}
