import React, { useMemo } from 'react';
import { DisplayMonitorItem } from '../types';

interface MonitorPickerProps {
  monitors: DisplayMonitorItem[];
  selectedId: string | null | undefined;
  onSelect: (monitorId: string) => void;
}

export const MonitorPicker: React.FC<MonitorPickerProps> = ({
  monitors,
  selectedId,
  onSelect,
}) => {
  const effectiveSelected = useMemo(() => {
    if (selectedId && monitors.some((m) => m.id === selectedId)) {
      return selectedId;
    }
    return monitors.find((m) => m.is_primary)?.id ?? monitors[0]?.id ?? null;
  }, [monitors, selectedId]);

  const layout = useMemo(() => {
    if (monitors.length === 0) {
      return { stageRatio: 16 / 9, boxes: [] };
    }
    const minX = Math.min(...monitors.map((m) => m.x));
    const minY = Math.min(...monitors.map((m) => m.y));
    const maxX = Math.max(...monitors.map((m) => m.x + m.width));
    const maxY = Math.max(...monitors.map((m) => m.y + m.height));
    const totalW = Math.max(1, maxX - minX);
    const totalH = Math.max(1, maxY - minY);

    return {
      stageRatio: totalW / totalH,
      boxes: monitors.map((m, idx) => ({
        monitor: m,
        idx,
        leftPct: ((m.x - minX) / totalW) * 100,
        topPct: ((m.y - minY) / totalH) * 100,
        widthPct: (m.width / totalW) * 100,
        heightPct: (m.height / totalH) * 100,
      })),
    };
  }, [monitors]);

  if (monitors.length === 0) {
    return <p className="muted-note">No active displays detected</p>;
  }

  return (
    <div className="monitor-picker">
      <div className="monitor-spatial-map" aria-label="Monitor arrangement">
        <div
          className="monitor-spatial-stage"
          style={{ '--stage-ratio': layout.stageRatio } as React.CSSProperties}
        >
          {layout.boxes.map(({ monitor, idx, leftPct, topPct, widthPct, heightPct }) => {
            const active = monitor.id === effectiveSelected;
            return (
              <button
                key={monitor.id}
                type="button"
                className={active ? 'monitor-tile active' : 'monitor-tile'}
                style={{
                  left: `calc(${leftPct}% + 3px)`,
                  top: `calc(${topPct}% + 3px)`,
                  width: `calc(${widthPct}% - 6px)`,
                  height: `calc(${heightPct}% - 6px)`,
                }}
                onClick={() => onSelect(monitor.id)}
              >
                <span className="monitor-number">{idx + 1}</span>
                <span className="monitor-res">
                  {monitor.width}x{monitor.height}
                </span>
                {monitor.is_primary && <span className="monitor-tag">Primary</span>}
              </button>
            );
          })}
        </div>
      </div>

      <div className="monitor-list">
        {monitors.map((m, idx) => {
          const active = m.id === effectiveSelected;
          return (
            <button
              key={m.id}
              type="button"
              className={active ? 'proc-chip active' : 'proc-chip'}
              onClick={() => onSelect(m.id)}
            >
              Display {idx + 1} ({m.width}x{m.height}){m.is_primary ? ' · Primary' : ''}
            </button>
          );
        })}
      </div>
    </div>
  );
};
