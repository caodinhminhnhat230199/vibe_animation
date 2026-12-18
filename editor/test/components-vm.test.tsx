// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ComponentsPanel } from '../src/panels/ComponentsPanel';
import { ViewModelPanel } from '../src/panels/ViewModelPanel';

describe('ComponentsPanel and ViewModelPanel', () => {
  afterEach(() => {
    cleanup();
  });

  it('inserts component instances and edits ViewModel overrides', () => {
    const apply = vi.fn(() => [99]);
    const core = {
      apply,
      components: () => ({
        artboards: [
          { id: 1, name: 'Main', width: 300, height: 120, active: true },
          { id: 100, name: 'Badge', width: 80, height: 40, viewModelId: 200 },
        ],
        instances: [
          {
            id: 50,
            parentId: 1,
            name: 'badge1',
            artboardId: 100,
            stateMachineName: '',
            viewModelId: 200,
            x: 10,
            y: 10,
            overrides: [],
          },
        ],
      }),
      viewModels: () => ({
        viewModels: [
          {
            id: 200,
            name: 'BadgeVM',
            properties: [
              { id: 201, name: 'label', vmKind: 'string' as const, numberValue: 0, boolDefault: false, stringValue: 'NEW', colorDefault: '#FF000000', enumValues: '' },
              { id: 202, name: 'on', vmKind: 'boolean' as const, numberValue: 0, boolDefault: false, stringValue: '', colorDefault: '#FF000000', enumValues: '' },
            ],
          },
        ],
        bindings: [],
      }),
    };
    const onSelect = vi.fn();
    render(
      <ComponentsPanel
        core={core}
        artboardId={1}
        selection={[50]}
        revision={1}
        edit={(run) => run()}
        onSelect={onSelect}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Insert' }));
    expect(apply).toHaveBeenCalledWith([{
      op: 'create',
      object: {
        type: 'ComponentInstance',
        parentId: 1,
        props: { name: 'badge2', artboardId: 100, x: 20, y: 20 },
      },
    }]);

    fireEvent.change(screen.getByLabelText('Override label'), { target: { value: 'SALE' } });
    expect(apply).toHaveBeenLastCalledWith([{
      op: 'create',
      object: {
        type: 'ViewModelOverride',
        parentId: 50,
        props: { vmPropertyId: 201, stringValue: 'SALE' },
      },
    }]);
  });

  it('creates ViewModel property bindings in edit mode and drives live controls in preview', () => {
    const apply = vi.fn(() => [300]);
    const playVmSetString = vi.fn(() => true);
    const playVmFireTrigger = vi.fn(() => true);
    const core = {
      apply,
      viewModels: () => ({
        viewModels: [{
          id: 200,
          name: 'VM',
          properties: [{
            id: 201,
            name: 'title',
            vmKind: 'string' as const,
            numberValue: 0,
            boolDefault: false,
            stringValue: 'Hi',
            colorDefault: '#FF000000',
            enumValues: '',
          }],
        }],
        bindings: [],
      }),
      playVmProperties: () => [
        { name: 'title', kind: 'string' as const, value: 'Hi' },
        { name: 'ping', kind: 'trigger' as const, value: null },
      ],
      playVmSetString,
      playVmFireTrigger,
    };

    const { rerender } = render(
      <ViewModelPanel core={core} artboardId={1} selection={[10]} revision={1} edit={(run) => run()} />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Bind' }));
    expect(apply).toHaveBeenCalledWith([{
      op: 'create',
      object: {
        type: 'PropertyBinding',
        parentId: 10,
        props: { vmPropertyId: 201, targetProperty: 'x', bindingDir: 'vmToTarget' },
      },
    }]);

    rerender(
      <ViewModelPanel core={core} artboardId={1} selection={[10]} revision={2} edit={(run) => run()} preview />,
    );
    fireEvent.change(screen.getByLabelText('Live title'), { target: { value: 'Go' } });
    expect(playVmSetString).toHaveBeenCalledWith('title', 'Go');
    fireEvent.click(screen.getByRole('button', { name: 'Fire' }));
    expect(playVmFireTrigger).toHaveBeenCalledWith('ping');
  });
});
