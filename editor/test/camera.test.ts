import { describe, expect, it } from 'vitest';
import { panBy, toArtboard, toScreen, wheel, wheelZoomFactor, zoom100, zoomAt, zoomToRect } from '../src/viewport/camera';

const near = (a: { x: number; y: number; zoom: number }, b: { x: number; y: number; zoom: number }) => {
  expect(a.x).toBeCloseTo(b.x, 9);
  expect(a.y).toBeCloseTo(b.y, 9);
  expect(a.zoom).toBeCloseTo(b.zoom, 9);
};

describe('camera', () => {
  it('screen_and_artboard_invert', () => {
    const c = { x: 10, y: 20, zoom: 2 };
    expect(toScreen(c, [5, 5])).toEqual([20, 30]);
    expect(toArtboard(c, [20, 30])).toEqual([5, 5]);
    expect(panBy(c, 3, -4)).toEqual({ x: 13, y: 16, zoom: 2 });
  });

  it('zoom_at_keeps_the_point', () => {
    expect(zoomAt({ x: 0, y: 0, zoom: 1 }, 100, 50, 2)).toEqual({ x: -100, y: -50, zoom: 2 });
  });

  it('zoom_clamps', () => {
    expect(zoomAt({ x: 0, y: 0, zoom: 200 }, 0, 0, 2).zoom).toBe(256);
    expect(zoomAt({ x: 0, y: 0, zoom: 0.03 }, 0, 0, 0.5).zoom).toBe(0.02);
  });

  it('wheel_zoom_factor', () => {
    expect(wheelZoomFactor(50)).toBe(0.5);
    expect(wheelZoomFactor(-50)).toBe(2);
    expect(wheelZoomFactor(500)).toBe(0.5);
    expect(wheelZoomFactor(0)).toBe(1);
  });

  it('wheel_pans_or_zooms', () => {
    const c = { x: 5, y: 6, zoom: 1 };
    const e = { deltaX: 3, deltaY: 4, deltaMode: 0, mod: false, x: 100, y: 50 };
    expect(wheel(c, e)).toEqual({ x: 2, y: 2, zoom: 1 });
    expect(wheel(c, { ...e, deltaMode: 1 })).toEqual({ x: -43, y: -58, zoom: 1 });
    expect(wheel(c, { ...e, mod: true })).toEqual(zoomAt(c, 100, 50, wheelZoomFactor(4)));
  });

  it('zoom_to_rect_and_100', () => {
    near(zoomToRect([0, 0, 400, 400], 1000, 600), { x: 248, y: 48, zoom: 1.26 });
    near(zoom100({ x: 248, y: 48, zoom: 1.26 }, 1000, 600), { x: 300, y: 100, zoom: 1 });
  });

  it('zoom_to_rect_falls_back_to_100_percent_when_undefined', () => {
    expect(zoomToRect([10, 10, 0, 0], 96, 96).zoom).toBe(1); // 0 / 0
    expect(zoomToRect([0, 0, 100, 100], 50, 50).zoom).toBe(1); // view smaller than the padding
    expect(zoomToRect([0, 0, 0, 0], 1000, 600).zoom).toBe(256); // a point zooms in as far as it goes
  });
});
