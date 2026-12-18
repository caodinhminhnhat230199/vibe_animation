import type { Edit } from '../app/edit';
import type { EditorCore } from '../core/editor-core';
import type {
  LayoutAlign,
  LayoutDirection,
  LayoutInfo,
  LayoutJustify,
  LayoutSizingMode,
} from '../core/types';

export function LayoutSection({
  core,
  nodeId,
  info,
  edit,
}: {
  core: Pick<EditorCore, 'apply'>;
  nodeId: number;
  info: LayoutInfo;
  edit: Edit;
}) {
  const { container, sizing } = info;
  const setContainer = (key: string, value: string | number | boolean) => {
    if (!container) return;
    edit(() => core.apply([{ op: 'set', id: container.id, key, value }]));
  };
  const setSizing = (key: string, value: string | number) => {
    edit(() => {
      if (sizing) {
        core.apply([{ op: 'set', id: sizing.id, key, value }]);
      } else {
        core.apply([{
          op: 'create',
          object: { type: 'LayoutSizing', parentId: nodeId, props: { [key]: value } },
        }]);
      }
    });
  };

  return (
    <section className="section layout-section" aria-label="Auto Layout">
      <div className="section-head">
        <span>Auto Layout</span>
        <button
          type="button"
          onClick={() => {
            edit(() => {
              if (container) {
                core.apply([{ op: 'delete', id: container.id }]);
              } else {
                core.apply([{
                  op: 'create',
                  object: {
                    type: 'LayoutContainer',
                    parentId: nodeId,
                    props: { direction: 'row', gap: 8, padLeft: 12, padRight: 12, padTop: 8, padBottom: 8 },
                  },
                }]);
              }
            });
          }}
        >{container ? 'Remove' : '+ Add'}</button>
      </div>
      {container && (
        <div className="layout-container-fields">
          <label className="field">
            <span>Direction</span>
            <select
              aria-label="Layout direction"
              value={container.direction}
              onChange={(e) => setContainer('direction', e.currentTarget.value as LayoutDirection)}
            >
              <option value="row">Row</option>
              <option value="column">Column</option>
            </select>
          </label>
          <label className="field">
            <span>Gap</span>
            <input
              type="number"
              aria-label="Layout gap"
              value={container.gap}
              onChange={(e) => {
                const n = Number(e.currentTarget.value);
                if (Number.isFinite(n)) setContainer('gap', Math.max(0, n));
              }}
            />
          </label>
          <label className="field">
            <span>Align</span>
            <select
              aria-label="Layout align items"
              value={container.alignItems}
              onChange={(e) => setContainer('alignItems', e.currentTarget.value as LayoutAlign)}
            >
              <option value="start">Start</option>
              <option value="center">Center</option>
              <option value="end">End</option>
              <option value="stretch">Stretch</option>
            </select>
          </label>
          <label className="field">
            <span>Justify</span>
            <select
              aria-label="Layout justify content"
              value={container.justifyContent}
              onChange={(e) => setContainer('justifyContent', e.currentTarget.value as LayoutJustify)}
            >
              <option value="start">Start</option>
              <option value="center">Center</option>
              <option value="end">End</option>
              <option value="spaceBetween">Space Between</option>
              <option value="spaceAround">Space Around</option>
              <option value="spaceEvenly">Space Evenly</option>
            </select>
          </label>
          <label className="field">
            <span>Wrap</span>
            <input
              type="checkbox"
              aria-label="Layout wrap"
              checked={container.layoutWrap}
              onChange={(e) => setContainer('layoutWrap', e.currentTarget.checked)}
            />
          </label>
        </div>
      )}
      <div className="layout-sizing-fields">
        <label className="field">
          <span>W Mode</span>
          <select
            aria-label="Width sizing mode"
            value={sizing?.widthMode ?? 'fixed'}
            onChange={(e) => setSizing('widthMode', e.currentTarget.value as LayoutSizingMode)}
          >
            <option value="fixed">Fixed</option>
            <option value="hug">Hug</option>
            <option value="fill">Fill</option>
          </select>
        </label>
        <label className="field">
          <span>H Mode</span>
          <select
            aria-label="Height sizing mode"
            value={sizing?.heightMode ?? 'fixed'}
            onChange={(e) => setSizing('heightMode', e.currentTarget.value as LayoutSizingMode)}
          >
            <option value="fixed">Fixed</option>
            <option value="hug">Hug</option>
            <option value="fill">Fill</option>
          </select>
        </label>
      </div>
    </section>
  );
}
