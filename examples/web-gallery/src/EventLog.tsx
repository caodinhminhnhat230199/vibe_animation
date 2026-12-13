/** The gallery's event log: `HH:MM:SS.mmm name payload` lines, newest first. */
export function EventLog({ lines }: { lines: string[] }) {
  return (
    <ol style={{ listStyle: 'none', padding: 0, fontFamily: 'ui-monospace, monospace', fontSize: 12 }}>
      {lines.map((line, i) => (
        <li key={i}>{line}</li>
      ))}
    </ol>
  );
}
