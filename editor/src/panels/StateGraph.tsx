import type { KeyboardEvent } from 'react';
import { editable } from '../app/dom';
import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import { useStore, type Store } from '../store/store';
import type { UiState } from '../store/ui';
import { NODE_H, NODE_W, type GraphEdge, type GraphNode } from './sm-graph';

export function StateGraph({ nodes, edges, ui, edit, core }: {
  nodes: GraphNode[]; edges: GraphEdge[];
  ui: Store<UiState>; edit: Edit; core: Pick<EditorCore, 'apply'>;
}) {
  const graphSel = useStore(ui, (s) => s.graphSel);

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (editable(e.target)) return;
    if (e.key === 'Backspace' || e.key === 'Delete') {
      e.preventDefault();
      e.stopPropagation();
      const sel = ui.get().graphSel;
      if (!sel) return;
      if (sel.kind === 'state') {
        const node = nodes.find((n) => n.id === sel.id);
        if (node?.fixed) {
          ui.set({ status: 'Entry, Any and Exit states cannot be deleted' });
          return;
        }
      }
      edit(() => {
        core.apply([{ op: 'delete', id: sel.id }]);
        ui.set({ graphSel: null });
      });
      return;
    }
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') {
      e.stopPropagation(); // never nudge canvas nodes from the graph
    }
  };

  return (
    <div
      className="sm-graph"
      tabIndex={0}
      aria-label="State machine graph"
      onKeyDown={onKey}
      onClick={() => ui.get().graphSel && ui.set({ graphSel: null })}
    >
      <svg width="100%" height="100%">
        <defs>
          <marker id="sm-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
            <path d="M 0 1.5 L 9 5 L 0 8.5 z" fill="context-stroke" />
          </marker>
        </defs>
        <g data-view="" transform="translate(0 0) scale(1)">
          {edges.map((edge) => {
            const selected = graphSel?.kind === 'transition' && graphSel.id === edge.id;
            return (
              <g
                key={edge.id}
                role="button"
                aria-label={`Transition ${edge.label}`}
                aria-pressed={selected}
                className={selected ? 'sm-edge selected' : 'sm-edge'}
                onClick={(e) => {
                  e.stopPropagation();
                  ui.set({ graphSel: { kind: 'transition', id: edge.id } });
                }}
              >
                <path className="hit" d={edge.path} />
                <path className="line" d={edge.path} markerEnd="url(#sm-arrow)" />
              </g>
            );
          })}
          {nodes.map((node) => {
            const selected = graphSel?.kind === 'state' && graphSel.id === node.id;
            const cls = ['sm-node', node.fixed ? 'fixed' : '', selected ? 'selected' : ''].filter(Boolean).join(' ');
            return (
              <g
                key={node.id}
                role="button"
                aria-label={`State ${node.label}`}
                aria-pressed={selected}
                className={cls}
                onClick={(e) => {
                  e.stopPropagation();
                  ui.set({ graphSel: { kind: 'state', id: node.id } });
                }}
              >
                <rect x={node.x - NODE_W / 2} y={node.y - NODE_H / 2} width={NODE_W} height={NODE_H} rx={6} />
                <text x={node.x} y={node.y} textAnchor="middle" dominantBaseline="central">{node.label}</text>
              </g>
            );
          })}
        </g>
      </svg>
    </div>
  );
}
