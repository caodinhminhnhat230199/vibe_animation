/// <reference types="vite/client" />

declare module '*.ttf?inline' {
  const src: string;
  export default src;
}

declare module 'virtual:vbie-viewer' {
  const script: string;
  export default script;
}
