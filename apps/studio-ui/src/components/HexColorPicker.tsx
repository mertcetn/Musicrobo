import React, { useCallback, useEffect, useRef, useState } from 'react';
import { hex6ToRgb, hex8ToRgba, rgbToHex, rgbaToHex8 } from '../types';

interface HexColorPickerProps {
  label: string;
  color: [number, number, number] | [number, number, number, number];
  allowAlpha?: boolean;
  onChange: (nextRgba: [number, number, number, number]) => void;
}

function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}

function rgbToHsv(r: number, g: number, b: number): [number, number, number] {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d > 1e-6) {
    if (max === r) {
      h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
    } else if (max === g) {
      h = ((b - r) / d + 2) * 60;
    } else {
      h = ((r - g) / d + 4) * 60;
    }
  }
  const s = max > 1e-6 ? d / max : 0;
  return [h, s, max];
}

function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const hh = (((h % 360) + 360) % 360) / 60;
  const c = v * s;
  const x = c * (1 - Math.abs((hh % 2) - 1));
  const m = v - c;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hh < 1) {
    [r1, g1, b1] = [c, x, 0];
  } else if (hh < 2) {
    [r1, g1, b1] = [x, c, 0];
  } else if (hh < 3) {
    [r1, g1, b1] = [0, c, x];
  } else if (hh < 4) {
    [r1, g1, b1] = [0, x, c];
  } else if (hh < 5) {
    [r1, g1, b1] = [x, 0, c];
  } else {
    [r1, g1, b1] = [c, 0, x];
  }
  return [clamp01(r1 + m), clamp01(g1 + m), clamp01(b1 + m)];
}

export const HexColorPicker: React.FC<HexColorPickerProps> = ({
  label,
  color,
  allowAlpha = false,
  onChange,
}) => {
  const r = clamp01(color[0]);
  const g = clamp01(color[1]);
  const b = clamp01(color[2]);
  const a = allowAlpha && color.length >= 4 ? clamp01(color[3] ?? 1) : 1;

  const [extH, s, v] = rgbToHsv(r, g, b);
  const [hue, setHue] = useState<number>(extH);
  const [open, setOpen] = useState(false);

  const formattedHex = allowAlpha ? rgbaToHex8([r, g, b, a]) : rgbToHex([r, g, b]);
  const [draftHex, setDraftHex] = useState(formattedHex);
  const [editingHex, setEditingHex] = useState(false);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);

  useEffect(() => {
    if (!draggingRef.current && s > 0.002 && v > 0.002) {
      setHue(extH);
    }
  }, [extH, s, v]);

  useEffect(() => {
    if (!editingHex) {
      setDraftHex(formattedHex);
    }
  }, [formattedHex, editingHex]);

  useEffect(() => {
    if (!open) return;
    const onDocPointerDown = (ev: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(ev.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape') {
        setOpen(false);
      }
    };
    window.addEventListener('pointerdown', onDocPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('pointerdown', onDocPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const emitHsva = useCallback(
    (nextH: number, nextS: number, nextV: number, nextA: number) => {
      const [nr, nbG, nbB] = hsvToRgb(nextH, clamp01(nextS), clamp01(nextV));
      onChange([nr, nbG, nbB, allowAlpha ? clamp01(nextA) : 1]);
    },
    [allowAlpha, onChange],
  );

  const handleHexInput = (raw: string) => {
    setDraftHex(raw);
    if (allowAlpha) {
      const parsed = hex8ToRgba(raw);
      if (parsed) {
        onChange(parsed);
      }
    } else {
      const parsed = hex6ToRgb(raw);
      if (parsed) {
        onChange([parsed[0], parsed[1], parsed[2], 1]);
      }
    }
  };

  const commitHexDraft = () => {
    setEditingHex(false);
    setDraftHex(formattedHex);
  };

  const bindTrackDrag = (
    onMoveRatio: (rx: number, ry: number) => void,
  ): React.PointerEventHandler<HTMLDivElement> => {
    return (e) => {
      e.preventDefault();
      const target = e.currentTarget;
      target.setPointerCapture(e.pointerId);
      draggingRef.current = true;

      const updateAt = (clientX: number, clientY: number) => {
        const box = target.getBoundingClientRect();
        const rx = clamp01((clientX - box.left) / Math.max(1, box.width));
        const ry = clamp01((clientY - box.top) / Math.max(1, box.height));
        onMoveRatio(rx, ry);
      };

      updateAt(e.clientX, e.clientY);

      const handleMove = (ev: PointerEvent) => {
        updateAt(ev.clientX, ev.clientY);
      };
      const handleUp = () => {
        draggingRef.current = false;
        window.removeEventListener('pointermove', handleMove);
        window.removeEventListener('pointerup', handleUp);
        window.removeEventListener('pointercancel', handleUp);
      };
      window.addEventListener('pointermove', handleMove);
      window.addEventListener('pointerup', handleUp);
      window.addEventListener('pointercancel', handleUp);
    };
  };

  const rByte = Math.round(r * 255);
  const gByte = Math.round(g * 255);
  const bByte = Math.round(b * 255);
  const swatchRgba = `rgba(${rByte}, ${gByte}, ${bByte}, ${a.toFixed(3)})`;
  const pureHueCss = `hsl(${Math.round(hue)}, 100%, 50%)`;

  return (
    <div ref={rootRef} className={open ? 'hex-picker open' : 'hex-picker'}>
      <div className="hex-picker-trigger">
        <button
          type="button"
          className="hex-swatch-btn"
          aria-label={`Choose ${label} color`}
          aria-expanded={open}
          onClick={() => setOpen((prev) => !prev)}
        >
          <span className="hex-swatch hex-checker">
            <span className="hex-swatch-fill" style={{ background: swatchRgba }} />
          </span>
        </button>

        <button
          type="button"
          className="hex-label-btn"
          onClick={() => setOpen((prev) => !prev)}
        >
          {label}
        </button>

        <input
          type="text"
          className="hex-input mono"
          aria-label={`${label} hex value`}
          spellCheck={false}
          maxLength={allowAlpha ? 9 : 7}
          value={editingHex ? draftHex : formattedHex}
          onFocus={() => {
            setDraftHex(formattedHex);
            setEditingHex(true);
          }}
          onChange={(e) => handleHexInput(e.target.value)}
          onBlur={commitHexDraft}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              commitHexDraft();
              (e.target as HTMLInputElement).blur();
            }
          }}
        />
      </div>

      {open && (
        <div className="hex-popover" role="dialog" aria-label={`${label} color picker`}>
          <div
            className="hex-sv-pad"
            style={{ backgroundColor: pureHueCss }}
            onPointerDown={bindTrackDrag((rx, ry) => emitHsva(hue, rx, 1 - ry, a))}
          >
            <div className="hex-sv-white" />
            <div className="hex-sv-black" />
            <div
              className="hex-sv-thumb"
              style={{
                left: `${s * 100}%`,
                top: `${(1 - v) * 100}%`,
              }}
            />
          </div>

          <div className="hex-sliders">
            <div
              className="hex-slider hex-hue-bar"
              aria-label="Hue"
              onPointerDown={bindTrackDrag((rx) => {
                const nextH = rx * 359.9;
                setHue(nextH);
                emitHsva(nextH, s, v, a);
              })}
            >
              <div
                className="hex-slider-thumb"
                style={{ left: `${(hue / 360) * 100}%` }}
              />
            </div>

            {allowAlpha && (
              <div className="hex-alpha-row">
                <div
                  className="hex-slider hex-alpha-bar hex-checker"
                  aria-label="Alpha transparency"
                  onPointerDown={bindTrackDrag((rx) => emitHsva(hue, s, v, rx))}
                >
                  <div
                    className="hex-alpha-gradient"
                    style={{
                      background: `linear-gradient(to right, rgba(${rByte}, ${gByte}, ${bByte}, 0), rgba(${rByte}, ${gByte}, ${bByte}, 1))`,
                    }}
                  />
                  <div
                    className="hex-slider-thumb"
                    style={{ left: `${a * 100}%` }}
                  />
                </div>
                <span className="hex-alpha-pct mono">{Math.round(a * 100)}%</span>
              </div>
            )}
          </div>

          <div className="hex-popover-footer">
            <span className="hex-swatch hex-checker">
              <span className="hex-swatch-fill" style={{ background: swatchRgba }} />
            </span>
            <input
              type="text"
              className="hex-popover-input mono"
              aria-label={`${label} hex code`}
              spellCheck={false}
              maxLength={allowAlpha ? 9 : 7}
              value={editingHex ? draftHex : formattedHex}
              onFocus={() => {
                setDraftHex(formattedHex);
                setEditingHex(true);
              }}
              onChange={(e) => handleHexInput(e.target.value)}
              onBlur={commitHexDraft}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  commitHexDraft();
                  (e.target as HTMLInputElement).blur();
                }
              }}
            />
          </div>
        </div>
      )}
    </div>
  );
};
