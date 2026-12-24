import { expect, it } from 'vitest';
import { stepLabel } from '../src/app/agent-tool-text';

const batch = (...ops: string[]) => stepLabel('apply_commands', { commands: ops.map((op) => ({ op })) });

it('says in plain words what a step does', () => {
  expect(batch('create', 'set', 'set', 'addPath', 'setSize', 'setKeyframe', 'addAnimation')).toBe('Draw · Adjust · Animate');
  expect(batch('addStateMachine', 'addState', 'addListenerAction', 'addCondition', 'addEvent')).toBe('Add interaction');
  expect(batch('addEventKey', 'pasteKeyframes', 'keyed')).toBe('Animate');
  expect(batch('addBone', 'bindSkin', 'addConstraint')).toBe('Rig');
  expect(batch('group', 'move', 'delete')).toBe('Arrange · Remove');
  expect(stepLabel('apply_commands', { commands: [null, 3] })).toBe('Adjust');
  expect(stepLabel('apply_commands', { commands: [] })).toBe('Edit');
  expect(stepLabel('import_svg', {})).toBe('Import SVG');
  expect(stepLabel('render_strip', { count: 3 })).toBe('Watch the motion');
  expect(stepLabel('measure_text', {})).toBe('Measure text');
});
