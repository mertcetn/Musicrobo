import React, { useEffect, useMemo, useRef, useState } from 'react';
import { CustomShapeDef, pointsToSvgPath } from '../types';
import { UploadIcon } from './Icons';

interface ShapeStudioCanvasProps {
  customShape: CustomShapeDef;
  primaryHex: string;
  secondaryHex: string;
  onChange: (next: CustomShapeDef) => void;
  onError: (msg: string) => void;
}

const DEFAULT_SPLINE_POINTS: [number, number][] = [
  [0.14, 0.52],
  [0.32, 0.28],
  [0.5, 0.52],
  [0.68, 0.72],
  [0.86, 0.48],
];

const RING_TEMPLATE_POINTS: [number, number][] = Array.from({ length: 8 }, (_, idx) => {
  const angle = (idx / 8) * Math.PI * 2 - Math.PI / 2;
  const r = idx % 2 === 0 ? 0.34 : 0.22;
  return [
    Number((0.5 + Math.cos(angle) * r).toFixed(3)),
    Number((0.5 + Math.sin(angle) * r).toFixed(3)),
  ];
});

export const ShapeStudioCanvas: React.FC<ShapeStudioCanvasProps> = ({
  customShape,
  primaryHex,
  secondaryHex,
  onChange,
  onError,
}) => {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [draggingIdx, setDraggingIdx] = useState<number | null>(null);
  const [dropActive, setDropActive] = useState(false);

  const isSvgDoc = customShape.svg_path_or_doc.trim().startsWith('<');

  const safeSvgPreviewUrl = useMemo(() => {
    if (!isSvgDoc) return null;
    const blob = new Blob([customShape.svg_path_or_doc], { type: 'image/svg+xml' });
    return URL.createObjectURL(blob);
  }, [isSvgDoc, customShape.svg_path_or_doc]);

  useEffect(() => {
    return () => {
      if (safeSvgPreviewUrl) {
        URL.revokeObjectURL(safeSvgPreviewUrl);
      }
    };
  }, [safeSvgPreviewUrl]);

  const toNormalizedCoords = (clientX: number, clientY: number): [number, number] => {
    const el = svgRef.current;
    if (!el) return [0.5, 0.5];
    const rect = el.getBoundingClientRect();
    const x = Math.max(0.05, Math.min(0.95, (clientX - rect.left) / rect.width));
    const y = Math.max(0.05, Math.min(0.95, (clientY - rect.top) / rect.height));
    return [Number(x.toFixed(4)), Number(y.toFixed(4))];
  };

  const updatePoints = (nextPoints: [number, number][], closed = customShape.closed) => {
    const svgPath = pointsToSvgPath(nextPoints, closed);
    onChange({
      ...customShape,
      control_points: nextPoints,
      svg_path_or_doc: svgPath,
      closed,
    });
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0 || isSvgDoc) return;
    if (draggingIdx !== null) return;
    const pt = toNormalizedCoords(e.clientX, e.clientY);
    const pts = [...customShape.control_points, pt];
    updatePoints(pts);
    setDraggingIdx(pts.length - 1);
  };

  const handlePointPointerDown = (idx: number, e: React.PointerEvent<SVGCircleElement>) => {
    e.stopPropagation();
    if (e.button === 2) {
      if (customShape.control_points.length > 2) {
        updatePoints(customShape.control_points.filter((_, i) => i !== idx));
      }
      return;
    }
    if (e.button === 0) {
      setDraggingIdx(idx);
      svgRef.current?.setPointerCapture(e.pointerId);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (draggingIdx === null) return;
    const pt = toNormalizedCoords(e.clientX, e.clientY);
    const next = customShape.control_points.map((cur, i) => (i === draggingIdx ? pt : cur));
    updatePoints(next);
  };

  const handlePointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    if (draggingIdx !== null) {
      setDraggingIdx(null);
      if (svgRef.current?.hasPointerCapture(e.pointerId)) {
        svgRef.current.releasePointerCapture(e.pointerId);
      }
    }
  };

  const loadSvgFile = async (file: File) => {
    if (file.size > 262_144) {
      onError('SVG file exceeds 256 KB limit');
      return;
    }
    const text = await file.text();
    if (!text.includes('<svg') && !text.includes('<path')) {
      onError('Selected file is not a valid SVG vector file');
      return;
    }
    const cleanName = file.name.replace(/\.svg$/i, '') || 'Imported SVG';
    onChange({
      ...customShape,
      name: cleanName,
      svg_path_or_doc: text,
      control_points: [],
    });
  };

  const handleDrop = async (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDropActive(false);
    const file = e.dataTransfer.files?.[0];
    if (file) {
      await loadSvgFile(file);
    }
  };

  const previewPath = useMemo(() => {
    if (customShape.control_points.length >= 2) {
      return pointsToSvgPath(customShape.control_points, customShape.closed);
    }
    return isSvgDoc ? '' : customShape.svg_path_or_doc;
  }, [customShape.control_points, customShape.closed, customShape.svg_path_or_doc, isSvgDoc]);

  return (
    <div className="shape-studio-grid">
      <div
        className={`canvas-stage ${dropActive ? 'drop-active' : ''}`}
        onDragOver={(e) => {
          e.preventDefault();
          setDropActive(true);
        }}
        onDragLeave={() => setDropActive(false)}
        onDrop={handleDrop}
      >
        <div className="canvas-toolbar">
          <span className="canvas-hint">
            {isSvgDoc
              ? 'Imported SVG vector document'
              : 'Click to add point, drag to sculpt, right-click to remove'}
          </span>
          <div className="canvas-actions">
            <button
              type="button"
              className="btn-subtle"
              onClick={() => updatePoints(DEFAULT_SPLINE_POINTS, false)}
            >
              Wave spline
            </button>
            <button
              type="button"
              className="btn-subtle"
              onClick={() => updatePoints(RING_TEMPLATE_POINTS, true)}
            >
              Petal loop
            </button>
            <button
              type="button"
              className="btn-subtle"
              onClick={() => fileInputRef.current?.click()}
            >
              <UploadIcon />
              <span>Import .svg</span>
            </button>
            <input
              ref={fileInputRef}
              type="file"
              accept=".svg,image/svg+xml"
              hidden
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) {
                  void loadSvgFile(file);
                }
                e.target.value = '';
              }}
            />
          </div>
        </div>

        <div className="canvas-viewport">
          {safeSvgPreviewUrl ? (
            <div className="svg-doc-preview">
              <img
                src={safeSvgPreviewUrl}
                alt="Imported SVG vector preview"
                style={{
                  transform: `rotate(${customShape.rotation_deg ?? 0}deg) scale(${customShape.scale ?? 1.0})`,
                }}
              />
            </div>
          ) : (
            <svg
              ref={svgRef}
              viewBox="0 0 1 1"
              className="bezier-svg"
              onPointerDown={handleCanvasPointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onContextMenu={(e) => e.preventDefault()}
            >
              <defs>
                <linearGradient id="shapePreviewGrad" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0%" stopColor={primaryHex} />
                  <stop offset="100%" stopColor={secondaryHex} />
                </linearGradient>
              </defs>

              <circle
                cx="0.5"
                cy="0.5"
                r="0.34"
                fill="none"
                stroke="rgba(237,237,237,0.08)"
                strokeWidth="0.003"
                strokeDasharray="0.015 0.015"
              />
              <line x1="0.5" y1="0" x2="0.5" y2="1" stroke="rgba(237,237,237,0.06)" strokeWidth="0.002" />
              <line x1="0" y1="0.5" x2="1" y2="0.5" stroke="rgba(237,237,237,0.06)" strokeWidth="0.002" />
              <circle cx="0.5" cy="0.5" r="0.007" fill="rgba(237,237,237,0.22)" />

              {previewPath && (
                <path
                  d={previewPath}
                  fill="none"
                  stroke="url(#shapePreviewGrad)"
                  strokeWidth="0.009"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                />
              )}

              {customShape.control_points.map(([px, py], idx) => (
                <circle
                  key={idx}
                  cx={px}
                  cy={py}
                  r={draggingIdx === idx ? 0.022 : 0.016}
                  fill={draggingIdx === idx ? '#e5a03b' : '#141415'}
                  stroke={draggingIdx === idx ? '#ededed' : '#e5a03b'}
                  strokeWidth="0.006"
                  className="control-dot"
                  onPointerDown={(e) => handlePointPointerDown(idx, e)}
                />
              ))}
            </svg>
          )}
        </div>
      </div>

      <div className="shape-inspector">
        <label className="field-group">
          <span>Shape label</span>
          <input
            type="text"
            value={customShape.name}
            onChange={(e) => onChange({ ...customShape, name: e.target.value })}
          />
        </label>

        <label className="slider-row">
          <div className="slider-meta">
            <span>SVG / shape scale</span>
            <span className="mono">{(customShape.scale ?? 1.0).toFixed(2)}x</span>
          </div>
          <input
            type="range"
            min={0.4}
            max={2.2}
            step={0.05}
            value={customShape.scale ?? 1.0}
            onChange={(e) =>
              onChange({ ...customShape, scale: parseFloat(e.target.value) })
            }
          />
        </label>

        <div className="toggle-row">
          <label className="toggle-switch">
            <span>Closed loop</span>
            <span className="toggle-switch-control">
              <input
                type="checkbox"
                checked={customShape.closed}
                onChange={(e) => {
                  if (customShape.control_points.length >= 2) {
                    updatePoints(customShape.control_points, e.target.checked);
                  } else {
                    onChange({ ...customShape, closed: e.target.checked });
                  }
                }}
              />
              <span className="toggle-track">
                <span className="toggle-thumb" />
              </span>
            </span>
          </label>

          <label className="toggle-switch">
            <span>Neon contour</span>
            <span className="toggle-switch-control">
              <input
                type="checkbox"
                checked={customShape.show_contour}
                onChange={(e) => onChange({ ...customShape, show_contour: e.target.checked })}
              />
              <span className="toggle-track">
                <span className="toggle-thumb" />
              </span>
            </span>
          </label>

          {isSvgDoc && (
            <label className="toggle-switch">
              <span>Show SVG artwork</span>
              <span className="toggle-switch-control">
                <input
                  type="checkbox"
                  checked={customShape.show_svg_artwork ?? true}
                  onChange={(e) =>
                    onChange({ ...customShape, show_svg_artwork: e.target.checked })
                  }
                />
                <span className="toggle-track">
                  <span className="toggle-thumb" />
                </span>
              </span>
            </label>
          )}
        </div>

        <label className="field-group">
          <span>SVG path data or document</span>
          <textarea
            className="code-input"
            rows={7}
            spellCheck={false}
            value={customShape.svg_path_or_doc}
            onChange={(e) =>
              onChange({
                ...customShape,
                svg_path_or_doc: e.target.value,
                control_points: [],
              })
            }
          />
        </label>
      </div>
    </div>
  );
};
