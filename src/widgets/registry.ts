import type { WidgetModule } from '../types/widget';
import { notesWidget } from './notes';

/**
 * Modular Widget Registry for Yoomi Island.
 *
 * Adding a new widget module in the future takes just 2 steps:
 * 1. Create a folder `src/widgets/<your-widget>/` exporting a `WidgetModule`
 *    (with `id`, `name`, `icon`, `order`, `CompactView`, `FullView`, and optional `MiniBadge`).
 * 2. Import it below and add it to the `rawWidgets` array — the Dynamic Island
 *    navigation tabs, views, and settings overview pick it up automatically.
 */
const rawWidgets: WidgetModule[] = [
  notesWidget,
];

export const registeredWidgets: WidgetModule[] = [...rawWidgets].sort(
  (a, b) => a.order - b.order
);

export function getWidgetById(id: string): WidgetModule | undefined {
  return registeredWidgets.find((widget) => widget.id === id);
}
