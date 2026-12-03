/**
 * The person's Home widgets: the documents (artifacts among them) and
 * databases they show live on Home, kept on the server so they follow the
 * person across devices. Only the person adds, changes or removes their own.
 */

import type { dssFetch } from './client';
import type { AddHomeWidgetRequest } from './generated/schemas/addHomeWidgetRequest';
import type { HomeWidgetOrderRequest } from './generated/schemas/homeWidgetOrderRequest';
import type { HomeWidgetResponse } from './generated/schemas/homeWidgetResponse';
import type { HomeWidgetSettings } from './generated/schemas/homeWidgetSettings';
import type { HomeWidgetSize } from './generated/schemas/homeWidgetSize';
import type { HomeWidgetsResponse } from './generated/schemas/homeWidgetsResponse';

/** An item on the person's Home, with how it shows. */
export type HomeWidget = HomeWidgetResponse;

/**
 * How a widget shows: an artifact's scene and props, its last height, and
 * the grid cells it spans.
 */
/** The cells a widget spans on desktop Home's grid. */
export type { HomeWidgetSettings, HomeWidgetSize };

/** The kind of item a widget shows. */
export type HomeWidgetItemType = HomeWidget['itemType'];

export function createHomeWidgetsClient(fetch: typeof dssFetch) {
  return {
    /** The items on the person's Home that they can still open, in order. */
    async list() {
      return await fetch<HomeWidgetsResponse>('/home-widgets');
    },
    /** Add an item last on the person's Home; 409 when Home is full. */
    async add(request: AddHomeWidgetRequest) {
      return await fetch('/home-widgets', {
        method: 'POST',
        body: JSON.stringify(request),
      });
    },
    /** Replace a widget's settings; 404 when it is not on the person's Home. */
    async update(itemId: string, settings: HomeWidgetSettings) {
      return await fetch(`/home-widgets/${encodeURIComponent(itemId)}`, {
        method: 'PATCH',
        body: JSON.stringify(settings),
      });
    },
    /** Remove an item from the person's Home. */
    async remove(itemId: string) {
      return await fetch(`/home-widgets/${encodeURIComponent(itemId)}`, {
        method: 'DELETE',
      });
    },
    /** Put the person's Home widgets in this order. */
    async reorder(itemIds: string[]) {
      const request: HomeWidgetOrderRequest = { itemIds };
      return await fetch('/home-widgets/order', {
        method: 'PUT',
        body: JSON.stringify(request),
      });
    },
  };
}
