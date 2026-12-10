/** Calls `onChange` whenever `devicePixelRatio` changes (another display, browser zoom); returns a disposer. */
export function watchDpr(onChange: () => void, win: Pick<Window, 'devicePixelRatio' | 'matchMedia'> = window): () => void {
  let mq: MediaQueryList;
  const fire = () => {
    mq.removeEventListener('change', fire);
    try {
      onChange();
    } finally {
      listen(); // the query matched the old ratio only
    }
  };
  const listen = () => {
    mq = win.matchMedia(`(resolution: ${win.devicePixelRatio}dppx)`);
    mq.addEventListener('change', fire);
  };
  listen();
  return () => mq.removeEventListener('change', fire);
}
