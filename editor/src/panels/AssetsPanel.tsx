import type { ArtboardInfo, AssetsInfo } from '../core/types';

export const ARTBOARD_PRESETS: { label: string; width: number; height: number }[] = [
  { label: 'Square 400×400', width: 400, height: 400 },
  { label: 'Card 800×600', width: 800, height: 600 },
  { label: 'Social 1080×1080', width: 1080, height: 1080 },
  { label: 'Mobile 390×844', width: 390, height: 844 },
  { label: 'HD 1280×720', width: 1280, height: 720 },
];

/** Converts `#AARRGGBB` into `#rrggbb` for `<input type="color">`. */
function toHex6(argb: string): string {
  const clean = argb.replace(/^#/, '');
  return clean.length === 8 ? `#${clean.slice(2).toLowerCase()}` : `#${clean.slice(0, 6).toLowerCase()}`;
}

/** Preserves the alpha channel of `prevArgb` when updating from a `#rrggbb` color picker value. */
function withAlpha(prevArgb: string, hex6: string): string {
  const clean = prevArgb.replace(/^#/, '');
  const alpha = clean.length === 8 ? clean.slice(0, 2).toUpperCase() : 'FF';
  return `#${alpha}${hex6.replace(/^#/, '').toUpperCase()}`;
}

export function ArtboardBar({
  artboards,
  onSelectArtboard,
  onAddArtboard,
  onDeleteArtboard,
}: {
  artboards: ArtboardInfo[];
  onSelectArtboard(id: number): void;
  onAddArtboard(width: number, height: number, name?: string): void;
  onDeleteArtboard(id: number): void;
}) {
  const active = artboards.find((a) => a.active) ?? artboards[0];
  return (
    <div className="artboard-bar">
      <select
        aria-label="Active artboard"
        value={active ? String(active.id) : ''}
        onChange={(e) => {
          const id = Number(e.currentTarget.value);
          e.currentTarget.blur();
          if (Number.isFinite(id)) onSelectArtboard(id);
        }}
      >
        {artboards.map((a) => (
          <option key={a.id} value={String(a.id)}>
            {a.name || `Artboard ${a.id}`} ({Math.round(a.width)}×{Math.round(a.height)})
          </option>
        ))}
      </select>
      {/* A "+" button over a transparent native select, so the preset list stays a real menu. */}
      <span className="artboard-add" title="Add artboard">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M8 3v10M3 8h10" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
        <select
          aria-label="Add artboard"
          value=""
          onChange={(e) => {
            const idx = Number(e.currentTarget.value);
            e.currentTarget.blur();
            const preset = ARTBOARD_PRESETS[idx];
            if (preset) onAddArtboard(preset.width, preset.height);
          }}
        >
          <option value="" hidden>Add artboard</option>
          {ARTBOARD_PRESETS.map((p, i) => (
            <option key={p.label} value={String(i)}>{p.label}</option>
          ))}
        </select>
      </span>
      <button
        type="button"
        className="artboard-delete"
        aria-label="Delete artboard"
        title={artboards.length > 1 ? 'Delete artboard' : 'The last artboard cannot be deleted'}
        disabled={artboards.length < 2}
        onClick={() => active && onDeleteArtboard(active.id)}
      >
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.5 8.5h6l.5-8.5" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
    </div>
  );
}

export function AssetsPanel({
  assets,
  hasSelection,
  onUpdateSwatch,
  onApplySwatch,
  onDeleteAsset,
}: {
  assets: AssetsInfo;
  hasSelection: boolean;
  onUpdateSwatch(objectIds: number[], nextColor: string): void;
  onApplySwatch(color: string): void;
  onDeleteAsset(id: number): void;
}) {
  return (
    <div className="assets-panel" aria-label="Document assets">
      <section className="assets-sec">
        <header>Colors ({assets.swatches.length})</header>
        {assets.swatches.length === 0
          ? <div className="assets-empty">No colors in document</div>
          : assets.swatches.map((s) => (
            <div key={s.color} className="swatch-row">
              <input
                type="color"
                aria-label={`Edit swatch ${s.color}`}
                value={toHex6(s.color)}
                onChange={(e) => onUpdateSwatch(s.objectIds, withAlpha(s.color, e.currentTarget.value))}
              />
              <span className="swatch-hex">{s.color}</span>
              <span className="swatch-count">×{s.count}</span>
              {hasSelection && (
                <button
                  type="button"
                  className="swatch-apply"
                  title="Apply to selected shape"
                  onClick={() => onApplySwatch(s.color)}
                >
                  Apply
                </button>
              )}
            </div>
          ))}
      </section>
      <section className="assets-sec">
        <header>Fonts ({assets.fonts.length})</header>
        {assets.fonts.length === 0
          ? <div className="assets-empty">No embedded fonts</div>
          : assets.fonts.map((f) => (
            <div key={f.id} className="asset-row">
              <span className="asset-name">{f.name || `Font ${f.id}`}</span>
              <span className="swatch-count">{Math.max(1, Math.round(f.byteLength / 1024))} KB · ×{f.usageCount}</span>
              {f.usageCount === 0 && (
                <button type="button" aria-label={`Delete font ${f.name || f.id}`} onClick={() => onDeleteAsset(f.id)}>
                  Delete
                </button>
              )}
            </div>
          ))}
      </section>
      <section className="assets-sec">
        <header>Images ({assets.images.length})</header>
        {assets.images.length === 0
          ? <div className="assets-empty">No embedded images</div>
          : assets.images.map((img) => (
            <div key={img.id} className="asset-row">
              <span className="asset-name">{img.name || `Image ${img.id}`}</span>
              <span className="swatch-count">{Math.max(1, Math.round(img.byteLength / 1024))} KB · ×{img.usageCount}</span>
              {img.usageCount === 0 && (
                <button type="button" aria-label={`Delete image ${img.name || img.id}`} onClick={() => onDeleteAsset(img.id)}>
                  Delete
                </button>
              )}
            </div>
          ))}
      </section>
    </div>
  );
}
