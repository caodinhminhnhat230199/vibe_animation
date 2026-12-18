import { describe, expect, it } from 'vitest';
import type { ShapeInfo } from '../src/core/types';
import { buildDirectGizmos, directDragCommands, pickDirectHandle } from '../src/tools/direct-handles';

const rectShapeWithGradient: ShapeInfo = {
  box: [-50, -50, 50, 50],
  geometry: [{ id: 10, type: 'Rect' }],
  fills: [{
    id: 11,
    index: 1,
    fillRule: 'nonzero',
    paint: { id: 12, type: 'LinearGradient', startX: -40, startY: 0, endX: 40, endY: 0, stops: [] },
  }],
  strokes: [],
};

describe('direct canvas handles', () => {
  it('picks_and_drags_linear_gradient_handles_in_local_space', () => {
    const gizmos = buildDirectGizmos({
      id: 2,
      world: [1, 0, 0, 1, 200, 150],
      shape: rectShapeWithGradient,
      cornerRadius: 12,
      nodeProps: { x: 200, y: 150, originX: 0, originY: 0, rotation: 0, scaleX: 1, scaleY: 1 },
    });
    expect(gizmos.gradient?.a).toEqual([160, 150]);
    expect(gizmos.gradient?.b).toEqual([240, 150]);

    const picked = pickDirectHandle(gizmos, [242, 150], 1, false);
    expect(picked?.kind).toBe('gradient');
    const cmds = directDragCommands(picked!, [260, 170]);
    expect(cmds).toEqual([
      { op: 'set', id: 12, key: 'endX', value: 60 },
      { op: 'set', id: 12, key: 'endY', value: 20 },
    ]);
  });

  it('picks_and_clamps_corner_radius_handle', () => {
    const gizmos = buildDirectGizmos({
      id: 2,
      world: [1, 0, 0, 1, 200, 150],
      shape: rectShapeWithGradient,
      cornerRadius: 12,
      nodeProps: null,
    });
    // Corner top-left is (150, 100); handle inset by 12 -> (162, 112).
    expect(gizmos.radius?.at).toEqual([162, 112]);
    const picked = pickDirectHandle(gizmos, [162, 112], 1, false);
    expect(picked?.kind).toBe('radius');
    expect(directDragCommands(picked!, [175, 130])).toEqual([{ op: 'set', id: 10, key: 'cornerRadius', value: 25 }]);
    // Clamps to maxRadius (50) and 0.
    expect(directDragCommands(picked!, [300, 300])).toEqual([{ op: 'set', id: 10, key: 'cornerRadius', value: 50 }]);
    expect(directDragCommands(picked!, [100, 90])).toEqual([{ op: 'set', id: 10, key: 'cornerRadius', value: 0 }]);
  });

  it('pivot_drag_compensates_xy_to_preserve_world_position', () => {
    const gizmos = buildDirectGizmos({
      id: 2,
      world: [1, 0, 0, 1, 200, 150],
      shape: null,
      cornerRadius: null,
      nodeProps: { x: 200, y: 150, originX: 0, originY: 0, rotation: 0, scaleX: 1, scaleY: 1 },
    });
    // Without Alt, pivot is not grabbed so moving the node remains primary.
    expect(pickDirectHandle(gizmos, [200, 150], 1, false)).toBeNull();
    const picked = pickDirectHandle(gizmos, [200, 150], 1, true);
    expect(picked?.kind).toBe('pivot');
    const cmds = directDragCommands(picked!, [220, 165]);
    expect(cmds).toEqual([
      { op: 'set', id: 2, key: 'originX', value: 20 },
      { op: 'set', id: 2, key: 'originY', value: 15 },
      { op: 'set', id: 2, key: 'x', value: 220 },
      { op: 'set', id: 2, key: 'y', value: 165 },
    ]);
  });
});
