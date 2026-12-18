import { useEffect, useMemo, useRef, useState } from 'react';
import { displayName } from '../io/files';
import { generateHandoffCode, type HandoffSpec, type HandoffTarget } from './handoff';

const TARGETS: { id: HandoffTarget; label: string }[] = [
  { id: 'react', label: 'React' },
  { id: 'web', label: 'Web' },
  { id: 'flutter', label: 'Flutter' },
];

export function CodeHandoffPanel({ spec }: { spec: HandoffSpec }) {
  const [target, setTarget] = useState<HandoffTarget>('react');
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number>(0);

  useEffect(() => () => clearTimeout(timerRef.current), []);

  const code = useMemo(() => generateHandoffCode(spec, target), [spec, target]);
  const vmPropCount = spec.viewModels.viewModels.reduce((sum, vm) => sum + vm.properties.length, 0);
  const inputCount = spec.machines.reduce((sum, sm) => sum + sm.inputs.length, 0);
  const fileStem = displayName(spec.fileName) || 'animation';
  const cliLang = target === 'flutter' ? 'dart' : 'ts';
  const cliExt = target === 'flutter' ? 'g.dart' : 'd.ts';

  const onCopy = () => {
    void navigator.clipboard?.writeText(code).catch(() => {});
    setCopied(true);
    clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="handoff-panel" aria-label="Code handoff">
      <div className="handoff-head">
        <div className="handoff-tabs" role="tablist" aria-label="Handoff target">
          {TARGETS.map((item) => (
            <button
              key={item.id}
              type="button"
              role="tab"
              aria-selected={target === item.id}
              onClick={() => setTarget(item.id)}
            >
              {item.label}
            </button>
          ))}
        </div>
        <button type="button" className="handoff-copy" onClick={onCopy}>
          {copied ? 'Copied!' : 'Copy'}
        </button>
      </div>
      <div className="handoff-chips">
        <span>{spec.machines.length} SM</span>
        <span>{inputCount} inputs</span>
        <span>{spec.events.length} events</span>
        <span>{spec.textRuns.length} text</span>
        <span>{vmPropCount} VM</span>
      </div>
      <pre className="handoff-code">
        <code>{code}</code>
      </pre>
      <div className="handoff-cli">
        <span className="handoff-cli-label">Typed wrapper CLI</span>
        <code>{`vbie codegen-types ${fileStem}.vbie.json --lang ${cliLang} --out ${fileStem}.${cliExt}`}</code>
      </div>
    </div>
  );
}
