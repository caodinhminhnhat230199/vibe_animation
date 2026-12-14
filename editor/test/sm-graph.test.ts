import { describe, expect, it } from 'vitest';
import type { AnimationInfo, InputInfo, LayerInfo } from '../src/core/types';
import { border, edgePath, fitView, graphEdges, graphNodes, nodeAt } from '../src/panels/sm-graph';

const anim = (id: number, name: string): AnimationInfo => ({
  id, name, duration: 0.1, loop: 'oneShot', speed: 1, properties: [], events: [],
});

const LAYER: LayerInfo = {
  id: 62,
  name: 'Main',
  states: [
    { id: 63, kind: 'entry', x: 80, y: 60 },
    { id: 64, kind: 'any', x: 240, y: 60 },
    { id: 65, kind: 'animation', x: 400, y: 60, animationId: 16, speed: 1, events: [] },
    { id: 66, kind: 'animation', x: 560, y: 60, animationId: 17, speed: 1, events: [] },
  ],
  transitions: [
    { id: 70, from: 63, to: 65, duration: 0, exitTime: 0, interruptible: false, interpolation: { type: 'linear' }, conditions: [] },
    { id: 71, from: 65, to: 66, duration: 0.1, exitTime: 0, interruptible: true, interpolation: { type: 'linear' }, conditions: [] },
    { id: 73, from: 66, to: 65, duration: 0.1, exitTime: 0, interruptible: true, interpolation: { type: 'linear' }, conditions: [] },
  ],
};

describe('sm-graph', () => {
  it('graph_nodes_label_and_fix', () => {
    const anims = [anim(16, 'Idle'), anim(17, 'Hover')];
    const inputs: InputInfo[] = [{ id: 90, type: 'number', name: 'level', value: 0 }];
    const nodes = graphNodes(LAYER, anims, inputs);
    expect(nodes.map((n) => n.label)).toEqual(['Entry', 'Any State', 'Idle', 'Hover']);
    expect(nodes.map((n) => n.fixed)).toEqual([true, true, false, false]);

    const extra: LayerInfo = {
      id: 1,
      name: 'L',
      states: [
        { id: 10, kind: 'blend1D', x: 0, y: 0, inputId: 90, blend: [], events: [] },
        { id: 11, kind: 'animation', x: 0, y: 0, animationId: 999, speed: 1, events: [] },
        { id: 12, kind: 'exit', x: 0, y: 0 },
      ],
      transitions: [],
    };
    expect(graphNodes(extra, anims, inputs).map((n) => [n.label, n.fixed])).toEqual([
      ['Blend level', false],
      ['?', false],
      ['Exit', true],
    ]);
  });

  it('border_clips_to_the_rect', () => {
    const node = { id: 1, kind: 'animation' as const, x: 0, y: 0, label: 'A', fixed: false };
    expect(border(node, [100, 100])).toEqual([18, 18]);
    expect(border(node, [100, 0])).toEqual([60, 0]);
  });

  it('edge_path_offsets_and_loops', () => {
    const a = { id: 1, kind: 'entry' as const, x: 80, y: 60, label: 'A', fixed: true };
    const b = { id: 2, kind: 'animation' as const, x: 400, y: 60, label: 'B', fixed: false };
    expect(edgePath(a, b, 0).path).toBe('M140 60 L340 60');
    expect(edgePath(a, b, 6).path).toBe('M140 66 L340 66');
    expect(edgePath(b, a, 6).path).toBe('M340 54 L140 54');
    expect(edgePath(a, a, 0)).toEqual({ path: 'M70 42 C50 0 110 0 90 42', mid: [80, 12] });
  });

  it('graph_edges_offset_pairs', () => {
    const nodes = graphNodes(LAYER, [anim(16, 'Idle'), anim(17, 'Hover')], []);
    const edges = graphEdges(LAYER, nodes);
    expect(edges.map((e) => e.label)).toEqual(['Entry → Idle', 'Idle → Hover', 'Hover → Idle']);
    expect(edges[0].path).toBe('M140 60 L340 60');
    expect(edges[1].path).not.toBe(edges[2].path);
    expect(edges[1].mid[1]).not.toBe(60);
    expect(edges[2].mid[1]).not.toBe(60);
  });

  it('node_at', () => {
    const a = { id: 1, kind: 'entry' as const, x: 80, y: 60, label: 'Entry', fixed: true };
    const b = { id: 2, kind: 'animation' as const, x: 80, y: 60, label: 'Idle', fixed: false };
    expect(nodeAt([a], [139, 77])).toBe(a);
    expect(nodeAt([a], [141, 60])).toBeNull();
    expect(nodeAt([a, b], [80, 60])).toBe(b);
  });

  it('fit_view', () => {
    expect(fitView([], 600, 200)).toEqual({ x: 0, y: 0, zoom: 1 });
    const n = { id: 1, kind: 'animation' as const, x: 60, y: 18, label: 'Idle', fixed: false };
    expect(fitView([n], 168, 84)).toEqual({ x: 24, y: 24, zoom: 1 });
  });
});
