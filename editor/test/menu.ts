import { fireEvent, screen } from '@testing-library/react';

/** Opens an application menu (File, Edit, …) and chooses the item whose label starts with `item`. */
export function chooseMenu(menu: string, item: string) {
  fireEvent.click(screen.getByRole('menuitem', { name: menu }));
  const escaped = item.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  fireEvent.click(screen.getByRole('menuitem', { name: new RegExp(`^${escaped}`) }));
}
