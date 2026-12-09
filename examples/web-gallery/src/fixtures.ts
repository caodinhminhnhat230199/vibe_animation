/// <reference types="vite/client" />

const urls = import.meta.glob<string>('../../../fixtures/*.{vbie,vbie.json}', {
  query: '?url',
  import: 'default',
  eager: true,
});

export const FIXTURES: { name: string; url: string }[] = Object.entries(urls)
  .map(([path, url]) => ({ name: path.slice(path.lastIndexOf('/') + 1), url }))
  .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
