export type WidgetKind =
  | 'visualizer'
  | 'playback_controls'
  | 'clock_info'
  | 'kinetic_lyrics';

export type PaletteMode = 'album_art' | 'custom';

export type LyricsRevealMode = 'paced_words' | 'instant_line';

export type ShapeMode =
  | 'radial_circle'
  | 'linear_wave'
  | 'star_polygon'
  | 'heart'
  | 'hexagon'
  | 'custom_svg';

export interface CustomShapeDef {
  name: string;
  svg_path_or_doc: string;
  control_points: [number, number][];
  closed: boolean;
  show_contour: boolean;
  scale?: number;
}

export type AudioSourcePreference =
  | { mode: 'auto_active_smtc' }
  | { mode: 'system_default' }
  | { mode: 'process_name'; process: string };

export interface NormalizedRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface WidgetStyle {
  bar_count: number;
  inner_radius_ratio: number;
  sensitivity: number;
  glow_intensity: number;
  palette_mode: PaletteMode;
  primary_color: [number, number, number];
  secondary_color: [number, number, number];
  show_album_art: boolean;
  spin_album_art: boolean;
  show_progress_bar: boolean;
  show_timer: boolean;
  glass_opacity: number;
  lyrics_font_size: number;
  lyrics_emphasis_scale: number;
  lyrics_offset_ms: number;
  lyrics_reveal_mode?: LyricsRevealMode;
  shape_mode: ShapeMode;
  custom_shape: CustomShapeDef;
}

export interface WidgetConfig {
  id: string;
  kind: WidgetKind;
  bounds: NormalizedRect;
  z_index: number;
  visible: boolean;
  style: WidgetStyle;
}

export interface WidgetProfile {
  version: number;
  profile_name: string;
  target_monitor?: string | null;
  max_fps?: number;
  render_scale?: number;
  audio_source: AudioSourcePreference;
  widgets: WidgetConfig[];
}

export interface DisplayMonitorItem {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  is_primary: boolean;
}

export interface SmtcSessionItem {
  app_id: string;
  title: string;
  artist: string;
  is_playing: boolean;
}

export interface AudioSourcesPayload {
  smtc_sessions: SmtcSessionItem[];
  running_processes: string[];
}

export const PRESET_LIST = [
  {
    name: 'Cosmic Clarity',
    subtitle: 'Radial circle, album-art palette, editorial synced lyrics',
  },
  {
    name: 'Neon Heartbeat',
    subtitle: 'Heart contour bars with magenta-cyan glow aura',
  },
  {
    name: 'Starlight Pulse',
    subtitle: '5-point star geometry with amber-violet spectrum spikes',
  },
  {
    name: 'Minimal Wave',
    subtitle: 'Clean horizontal audio ribbon without center artwork',
  },
] as const;

export const BUILTIN_SHAPES: { mode: ShapeMode; label: string; hint: string }[] = [
  { mode: 'radial_circle', label: 'Radial Circle', hint: 'Classic ring & vinyl core' },
  { mode: 'linear_wave', label: 'Linear Wave', hint: 'Horizontal mirrored spectrum' },
  { mode: 'star_polygon', label: 'Star', hint: '5-point geometric spikes' },
  { mode: 'heart', label: 'Heart', hint: 'Smooth Bezier heart loop' },
  { mode: 'hexagon', label: 'Hexagon', hint: '6-sided precision frame' },
  { mode: 'custom_svg', label: 'Custom Studio', hint: 'Spline canvas or .svg file' },
];

export function rgbToHex([r, g, b]: [number, number, number]): string {
  const toByte = (v: number) =>
    Math.round(Math.max(0, Math.min(1, v)) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

export function hexToRgb(hex: string): [number, number, number] {
  const cleaned = hex.replace('#', '').trim();
  if (cleaned.length !== 6) return [0.24, 0.84, 0.96];
  const r = parseInt(cleaned.slice(0, 2), 16) / 255;
  const g = parseInt(cleaned.slice(2, 4), 16) / 255;
  const b = parseInt(cleaned.slice(4, 6), 16) / 255;
  return [r, g, b];
}

export function pointsToSvgPath(points: [number, number][], closed: boolean): string {
  if (points.length < 2) return '';
  const n = points.length;
  const getPt = (idx: number): [number, number] => {
    if (closed) {
      const wrapped = ((idx % n) + n) % n;
      return points[wrapped];
    }
    const clamped = Math.max(0, Math.min(n - 1, idx));
    return points[clamped];
  };

  const fmt = (v: number) => v.toFixed(4);
  const start = getPt(0);
  const parts: string[] = [`M ${fmt(start[0])} ${fmt(start[1])}`];
  const segCount = closed ? n : n - 1;

  for (let i = 0; i < segCount; i += 1) {
    const p0 = getPt(i - 1);
    const p1 = getPt(i);
    const p2 = getPt(i + 1);
    const p3 = getPt(i + 2);

    const c1x = p1[0] + (p2[0] - p0[0]) / 6;
    const c1y = p1[1] + (p2[1] - p0[1]) / 6;
    const c2x = p2[0] - (p3[0] - p1[0]) / 6;
    const c2y = p2[1] - (p3[1] - p1[1]) / 6;
    parts.push(
      `C ${fmt(c1x)} ${fmt(c1y)}, ${fmt(c2x)} ${fmt(c2y)}, ${fmt(p2[0])} ${fmt(p2[1])}`,
    );
  }

  if (closed) {
    parts.push('Z');
  }
  return parts.join(' ');
}
