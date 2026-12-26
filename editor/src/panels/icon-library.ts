/** Icons and shapes drawn for vbie, on a 24 × 24 grid. `line` icons are strokes, so "Draw on" works on them. */
export interface Icon { name: string; group: string; kind: 'line' | 'solid'; d: string; words?: string }

const icons = (group: string, kind: Icon['kind'], list: [name: string, d: string, words?: string][]): Icon[] =>
  list.map(([name, d, words]) => ({ name, group, kind, d, ...(words && { words }) }));

export const ICONS: Icon[] = [
  ...icons('Interface', 'line', [
    ['Check', 'M4 12.5 9.500 18 20 6.500', 'done ok tick'],
    ['Close', 'M6 6 18 18M18 6 6 18', 'x cancel'],
    ['Plus', 'M12 5V19M5 12H19', 'add'],
    ['Minus', 'M5 12H19', 'remove'],
    ['Menu', 'M4 7H20M4 12H20M4 17H20', 'hamburger'],
    ['Search', 'M10.500 4A6.500 6.500 0 1 1 10.500 17A6.500 6.500 0 1 1 10.500 4ZM15.500 15.500 20 20', 'find magnifier'],
    ['Home', 'M4 11 12 4 20 11M6 9.500V20H18V9.500M10 20V14H14V20', 'house'],
    ['User', 'M12 4A4 4 0 1 1 12 12A4 4 0 1 1 12 4ZM4.500 20C5 16.500 8 15 12 15S19 16.500 19.500 20', 'person account profile'],
    ['Bell', 'M6 17V11A6 6 0 0 1 18 11V17L19.500 18.500H4.500L6 17ZM10 21H14', 'notification alarm'],
    ['Lock', 'M6 11H18V20H6ZM8.500 11V8A3.500 3.500 0 0 1 15.500 8V11M12 14.500V16.500', 'password security'],
    ['Eye', 'M2.500 12C5 7.500 8.300 5.500 12 5.500S19 7.500 21.500 12C19 16.500 15.700 18.500 12 18.500S5 16.500 2.500 12ZM12 9A3 3 0 1 1 12 15A3 3 0 1 1 12 9Z', 'view show'],
    ['Trash', 'M4.500 7H19.500M9.500 7V4.500H14.500V7M6.500 7 7.500 20H16.500L17.500 7M10.500 11V16M13.500 11V16', 'delete bin'],
    ['Edit', 'M5 19 6 15 16 5 19 8 9 18 5 19ZM14 7 17 10', 'pencil write'],
    ['Download', 'M12 4V15M7.500 10.500 12 15 16.500 10.500M5 19.500H19', 'save'],
    ['Upload', 'M12 15.500V4.500M7.500 9 12 4.500 16.500 9M5 19.500H19', 'share send'],
    ['Sliders', 'M4 8H12M17 8H20M4 16H7M12 16H20M14.500 5.500V10.500M9.500 13.500V18.500', 'settings filter'],
    ['Clock', 'M12 3.500A8.500 8.500 0 1 1 12 20.500A8.500 8.500 0 1 1 12 3.500ZM12 7.500V12L15 14', 'time'],
    ['Calendar', 'M4.500 6.500H19.500V20H4.500ZM4.500 10.500H19.500M8.500 4V8M15.500 4V8', 'date'],
    ['Mail', 'M3.500 6H20.500V18.500H3.500ZM3.500 7 12 13.500 20.500 7', 'email letter message'],
    ['Pin', 'M12 21C8 16.500 5.500 13.300 5.500 10A6.500 6.500 0 0 1 18.500 10C18.500 13.300 16 16.500 12 21ZM12 7.500A2.500 2.500 0 1 1 12 12.500A2.500 2.500 0 1 1 12 7.500Z', 'map location place'],
  ]),
  ...icons('Media and objects', 'line', [
    ['Camera', 'M3.500 8H8L9.500 5.500H14.500L16 8H20.500V19H3.500ZM12 10A3.500 3.500 0 1 1 12 17A3.500 3.500 0 1 1 12 10Z', 'photo'],
    ['Picture', 'M3.500 5H20.500V19H3.500ZM3.500 16 8.500 11 13 15.500 16 12.500 20.500 17M15.500 8.500H15.600', 'image photo'],
    ['Music', 'M9 17.500V6L19 4V15.500M6.500 15A2.500 2.500 0 1 1 6.500 20A2.500 2.500 0 1 1 6.500 15ZM16.500 13A2.500 2.500 0 1 1 16.500 18A2.500 2.500 0 1 1 16.500 13Z', 'note sound'],
    ['Speaker', 'M4 9.500H7.500L12 5.500V18.500L7.500 14.500H4ZM15.500 9C16.800 10.700 16.800 13.300 15.500 15M18 6.500C20.700 9.800 20.700 14.200 18 17.500', 'sound volume audio'],
    ['Phone', 'M7.500 3H16.500V21H7.500ZM11 18H13', 'mobile'],
    ['Cart', 'M3 4.500H5.500L8 15.500H18L20 8H6.300M9 18.500A1 1 0 1 1 9 20.500A1 1 0 1 1 9 18.500ZM17 18.500A1 1 0 1 1 17 20.500A1 1 0 1 1 17 18.500Z', 'shop buy basket'],
    ['Gift', 'M4 8.500H20V12.500H4ZM5.500 12.500V20.500H18.500V12.500M12 8.500V20.500M12 8.500C9 8.500 7 7.500 7 5.700S10.500 3.500 12 8.500C13.500 3.500 17 3.900 17 5.700S15 8.500 12 8.500Z', 'present box'],
    ['Card', 'M3 6H21V18.500H3ZM3 10H21M6.500 15H10', 'credit payment bank'],
    ['Trophy', 'M7.500 4H16.500V10A4.500 4.500 0 0 1 7.500 10ZM7.500 6H4.500C4.500 9 5.500 10.500 8 11M16.500 6H19.500C19.500 9 18.500 10.500 16 11M12 14.500V18M8.500 20.500H15.500V18H8.500Z', 'win cup award'],
    ['Bulb', 'M9 17C9 14.500 6 13.300 6 9.500A6 6 0 0 1 18 9.500C18 13.300 15 14.500 15 17ZM9.500 20.500H14.500', 'idea light lamp'],
    ['Cup', 'M5 8H16.500V14.500A5 5 0 0 1 11.500 19.500H10A5 5 0 0 1 5 14.500ZM16.500 10H18.500A2 2 0 0 1 18.500 15H16.400M8.500 3V5.500M13 3V5.500', 'coffee tea drink'],
    ['Rocket', 'M12 3C15.500 6 16 10 15 16H9C8 10 8.500 6 12 3ZM9 11 5.500 15V18.500L9 16M15 11 18.500 15V18.500L15 16M12 18.500V21.500M12 8A1.300 1.300 0 1 1 12 10.600A1.300 1.300 0 1 1 12 8Z', 'launch start space'],
  ]),
  ...icons('Shapes', 'solid', [
    ['Heart', 'M12 21C5.500 16 2.500 12.500 2.500 8.700A5.200 5.200 0 0 1 12 5.900A5.200 5.200 0 0 1 21.500 8.700C21.500 12.500 18.500 16 12 21Z', 'love like'],
    ['Star', 'M12 2.500 14.900 8.700 21.600 9.500 16.700 14.200 18 21 12 17.700 6 21 7.300 14.200 2.400 9.500 9.100 8.700Z', 'favorite rating'],
    ['Sparkle', 'M12 2C12.900 8.200 15.800 11.100 22 12C15.800 12.900 12.900 15.800 12 22C11.100 15.800 8.200 12.900 2 12C8.200 11.100 11.100 8.200 12 2Z', 'shine magic ai'],
    ['Bolt', 'M13.500 2 4.500 13.500H11L9.500 22 19.500 9.800H13Z', 'lightning energy flash'],
    ['Moon', 'M20 14.700A8.700 8.700 0 1 1 10 3A7 7 0 0 0 20 14.700Z', 'night sleep'],
    ['Drop', 'M12 2.500C16 7.500 18.500 11 18.500 14.500A6.500 6.500 0 0 1 5.500 14.500C5.500 11 8 7.500 12 2.500Z', 'water rain'],
    ['Flame', 'M12.500 2C13 6 18.500 8.500 18.500 14.500A6.500 6.500 0 0 1 5.500 14.500C5.500 11.500 7 10 8 8C8.700 9.500 9.500 10 10.500 10C11.500 7.500 11 4.500 12.500 2Z', 'fire hot streak'],
    ['Cloud', 'M7 19A4.500 4.500 0 0 1 6.500 10A6 6 0 0 1 17.900 9.600A4.800 4.800 0 0 1 17.500 19Z', 'weather sky'],
    ['Leaf', 'M4 20C3 10 9 4 20.500 3.500C21 15 15 21 6.500 18.500L4 20Z', 'plant nature'],
    ['Speech bubble', 'M4 4H20A1.500 1.500 0 0 1 21.500 5.500V15.500A1.500 1.500 0 0 1 20 17H12L7 21.500V17H4A1.500 1.500 0 0 1 2.500 15.500V5.500A1.500 1.500 0 0 1 4 4Z', 'chat message talk'],
    ['Shield', 'M12 2.500 20 5.500V11.500C20 16.500 16.500 20 12 21.800C7.500 20 4 16.500 4 11.500V5.500Z', 'safe security'],
    ['Flag', 'M5 2.500H7V4C11 2 14 6.500 20 4.500V14C14 16 11 11.500 7 13.500V21.500H5Z', 'country goal'],
    ['Play', 'M6 3.500 20 12 6 20.500Z', 'start video'],
    ['Pause', 'M6 4H10V20H6ZM14 4H18V20H14Z', 'stop video'],
    ['Block arrow', 'M3 9H12.500V4L21.500 12 12.500 20V15H3Z', 'right next direction'],
    ['Cross', 'M9 3H15V9H21V15H15V21H9V15H3V9H9Z', 'plus medical health'],
    ['Diamond', 'M12 2 21 12 12 22 3 12Z', 'rhombus'],
    ['Hexagon', 'M12 2 20.700 7V17L12 22 3.300 17V7Z', 'polygon'],
    ['Burst', 'M12 1.500 14.200 6.200 18.700 3.600 18 8.700 23 9.700 19.200 13.200 22 17.500 16.900 17.300 16.200 22.500 12 19.400 7.800 22.500 7.100 17.300 2 17.500 4.800 13.200 1 9.700 6 8.700 5.300 3.600 9.800 6.200Z', 'badge sale boom'],
    ['Ribbon', 'M2 7H22L18.500 12 22 17H2L5.500 12Z', 'banner label'],
  ]),
];

/** The icons whose name, group or words hold every word of `query`. */
export function findIcons(query: string): Icon[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return ICONS.filter((i) => words.every((w) => `${i.name} ${i.group} ${i.words ?? ''}`.toLowerCase().includes(w)));
}

/** An SVG file of `icon`, `size` units wide. `color` is '#RRGGBB'. */
export function iconSvg({ kind, d }: Icon, size: number, color: string): string {
  const paint = kind === 'solid' ? `fill="${color}"` : `fill="none" stroke="${color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24"><path d="${d}" ${paint}/></svg>`;
}
