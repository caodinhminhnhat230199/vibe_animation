// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LayoutSection } from '../src/panels/LayoutSection';

describe('LayoutSection', () => {
  afterEach(() => {
    cleanup();
  });

  it('adds and edits LayoutContainer and LayoutSizing commands', () => {
    const apply = vi.fn(() => [42]);
    const { rerender } = render(
      <LayoutSection
        core={{ apply }}
        nodeId={10}
        info={{ container: null, sizing: null }}
        edit={(run) => run()}
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: '+ Add' }));
    expect(apply).toHaveBeenCalledWith([{
      op: 'create',
      object: {
        type: 'LayoutContainer',
        parentId: 10,
        props: { direction: 'row', gap: 8, padLeft: 12, padRight: 12, padTop: 8, padBottom: 8 },
      },
    }]);

    fireEvent.change(screen.getByLabelText('Width sizing mode'), { target: { value: 'fill' } });
    expect(apply).toHaveBeenLastCalledWith([{
      op: 'create',
      object: { type: 'LayoutSizing', parentId: 10, props: { widthMode: 'fill' } },
    }]);

    rerender(
      <LayoutSection
        core={{ apply }}
        nodeId={10}
        info={{
          container: {
            id: 42,
            direction: 'row',
            gap: 8,
            padTop: 8,
            padRight: 12,
            padBottom: 8,
            padLeft: 12,
            alignItems: 'center',
            justifyContent: 'start',
            layoutWrap: false,
          },
          sizing: {
            id: 43,
            widthMode: 'fill',
            heightMode: 'hug',
            minWidth: 0,
            maxWidth: 0,
            minHeight: 0,
            maxHeight: 0,
            flexGrow: 1,
            alignSelf: 'auto',
          },
        }}
        edit={(run) => run()}
      />,
    );

    fireEvent.change(screen.getByLabelText('Layout gap'), { target: { value: '16' } });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 42, key: 'gap', value: 16 }]);
    fireEvent.change(screen.getByLabelText('Height sizing mode'), { target: { value: 'fixed' } });
    expect(apply).toHaveBeenLastCalledWith([{ op: 'set', id: 43, key: 'heightMode', value: 'fixed' }]);
  });
});
