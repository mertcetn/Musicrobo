export type WidgetKind =
  | 'visualizer'
  | 'playback_controls'
  | 'clock_info'
  | 'kinetic_lyrics';

export type PaletteMode = 'album_art' | 'custom';

export type ControlsThemeMode = 'system' | 'light' | 'dark';

export type ControlsAccentMode = 'custom' | 'wallpaper';

export type LyricsRevealMode = 'paced_words' | 'instant_line';

export type LyricsProviderMode = 'auto' | 'lrcmux' | 'lrclib';

export type ShapeMode =
  | 'radial_circle'
  | 'linear_wave'
  | 'star_polygon'
  | 'heart'
  | 'hexagon'
  | 'custom_svg';

export type BarShape = 'capsule' | 'sharp' | 'dots' | 'needle' | 'ribbon' | 'curve';

export type BarDirection = 'outward' | 'inward' | 'mirror';

export type ShapeAspectMode = 'fit' | 'stretch';

export interface CustomShapeDef {
  name: string;
  svg_path_or_doc: string;
  control_points: [number, number][];
  closed: boolean;
  show_contour: boolean;
  scale?: number;
  contour_thickness?: number;
  rotation_deg?: number;
  aspect_mode?: ShapeAspectMode;
  pulse_strength?: number;
  preserve_svg_colors?: boolean;
  max_contours?: number;
  show_svg_artwork?: boolean;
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
  bar_width?: number;
  bar_spacing?: number;
  bar_shape?: BarShape;
  bar_direction?: BarDirection;
  bar_style_script?: string;
  lyrics_style_script?: string;
  clock_font_size?: number;
  clock_style_script?: string;
  controls_theme?: ControlsThemeMode;
  controls_accent_mode?: ControlsAccentMode;
  controls_accent_color?: [number, number, number];
  controls_use_custom_bg?: boolean;
  controls_bg_rgba?: [number, number, number, number];
}

export interface StyleDiagnostic {
  line: number;
  message: string;
  severity: 'error' | 'warning';
}

export interface SvgComplexityReport {
  valid: boolean;
  error?: string | null;
  subpath_count: number;
  segment_count: number;
  filled_paths: number;
  estimated_instances: number;
  tier: 'safe' | 'moderate' | 'heavy';
  warning?: string | null;
  suggested_bar_count: number;
  suggested_max_contours: number;
}

export interface UserPresetMeta {
  name: string;
  file_stem: string;
  favorite: boolean;
}

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  latest_tag: string;
  release_url: string;
  update_available: boolean;
}

export interface RuntimeSyncState {
  edit_mode: boolean;
  profile_mtime_ms: number;
}

export const BAR_SHAPE_OPTIONS: { value: BarShape; label: string }[] = [
  { value: 'capsule', label: 'Capsule' },
  { value: 'sharp', label: 'Sharp' },
  { value: 'dots', label: 'Dots' },
  { value: 'needle', label: 'Needle' },
  { value: 'ribbon', label: 'Ribbon' },
  { value: 'curve', label: 'Curve' },
];

export const BAR_DIRECTION_OPTIONS: { value: BarDirection; label: string }[] = [
  { value: 'outward', label: 'Outward' },
  { value: 'inward', label: 'Inward' },
  { value: 'mirror', label: 'Mirror' },
];

export const LYRICS_SCRIPT_EXAMPLES: { name: string; script: string }[] = [
  {
    name: 'Sequential Rainbow',
    script: `color = rainbow(char_t + time * 0.2)
border = 1.2
border-color = black
glow = 0.7 if emphasis; 0.25 else
glow-color = rainbow(char_t + time * 0.2)`,
  },
  {
    name: 'Hollow Outline',
    script: `transparency = 1
border = 2.0 if emphasis; 1.4 else
border-color = #38d6f5 if emphasis; #ffffff else
glow = 1.2 if active; 0.4 else`,
  },
  {
    name: 'Editorial Random',
    script: `size = randfloat(0.65, 0.85) if connector; randfloat(1.4, 1.9) if emphasis; randfloat(0.95, 1.15) if normal; 1.0 else
rotation = randfloat(-6, 6) if emphasis; 0 else
color = album_secondary if emphasis; #f1f5f9 else
text-decoration = underline if emphasis; none else`,
  },
  {
    name: 'Gradient + Character Backdrop',
    script: `type = gradient
color = #ffffff
glow-color = album_primary
border = 1.2
border-color = #0f172a
background-color = rgba(10, 16, 28, 220)
background-transparency = 0.45
border-radius = 6`,
  },
  {
    name: 'RTL Arabic / Hebrew Glow',
    script: `direction = auto
type = neon
glow-color = album_secondary
glow = 1.3 if emphasis; 0.8 else
anim = slide-up`,
  },
];

export const BAR_SCRIPT_EXAMPLES: { name: string; script: string }[] = [
  {
    name: 'Sequential Rainbow',
    script: `color = rainbow(bar_t + time * 0.18)
tip-color = white if freq > 0.55; rainbow(bar_t + time * 0.18 + 0.08, 100, 72) else
width = 1.25 if bar_idx % 2 == 0; 0.9 else`,
  },
  {
    name: 'Custom Palette Wave',
    script: `color = palette(bar_t + time * 0.12, #ff0080, #7928ca, #00dfd8)
tip-color = white if freq > 0.5; palette(bar_t + time * 0.12 + 0.15, #ff0080, #7928ca, #00dfd8) else
glow = clamp(0.5 + freq * 1.4, 0.3, 2.0)`,
  },
  {
    name: 'Bass Reactive Spikes',
    script: `height = 1.55 if beat > 0.35; 1.0 else
shape = needle if freq > 0.45; capsule else
tip-color = #ff4fd8 if freq > 0.45; album_secondary else
glow = 1.8 if freq > 0.45; 0.8 else`,
  },
  {
    name: 'Floating Fireflies',
    script: `shape = dots
direction = mirror
width = 1.4
glow = clamp(0.6 + freq * 2.0, 0.4, 2.5)`,
  },
];

export const CLOCK_SCRIPT_EXAMPLES: { name: string; script: string }[] = [
  {
    name: 'Sequential Rainbow',
    script: `color = rainbow(char_t + time * 0.2)
border = 1.2
border-color = black
glow = 0.65
glow-color = rainbow(char_t + time * 0.2)`,
  },
  {
    name: 'Hollow Outline',
    script: `transparency = 1
border = 2.0
border-color = #ffffff
glow = 0.8`,
  },
  {
    name: 'Neon Accent',
    script: `type = neon
color = #ffffff
glow-color = album_primary
glow = 1.2`,
  },
  {
    name: 'Frosted Pill',
    script: `color = #f8fafc
background-color = rgba(15, 23, 42, 210)
background-transparency = 0.35
border-radius = 8
padding = 6`,
  },
  {
    name: 'Beat Reactive',
    script: `size = 1.0 + beat * 0.18
glow = 0.3 + beat * 1.2
glow-color = album_secondary`,
  },
];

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
  lyrics_provider?: LyricsProviderMode;
  onboarding_completed?: boolean;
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

export const BUILTIN_SHAPES: { mode: ShapeMode; label: string; hint: string }[] = [
  { mode: 'radial_circle', label: 'Radial circle', hint: 'Ring & vinyl core' },
  { mode: 'linear_wave', label: 'Linear wave', hint: 'Mirrored spectrum' },
  { mode: 'star_polygon', label: 'Star', hint: 'Five-point frame' },
  { mode: 'heart', label: 'Heart', hint: 'Bezier heart loop' },
  { mode: 'hexagon', label: 'Hexagon', hint: 'Six-sided frame' },
  { mode: 'custom_svg', label: 'Custom SVG', hint: 'Spline or vector file' },
];

export const BUILTIN_SVG_TEMPLATES: Record<ShapeMode, CustomShapeDef> = {
  radial_circle: {
    name: 'Radial Circle',
    svg_path_or_doc: `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">\n  <circle cx="50" cy="50" r="40" fill="none" stroke="white" stroke-width="1.5" />\n</svg>`,
    control_points: [],
    closed: true,
    show_contour: true,
    scale: 0.56,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'fit',
    pulse_strength: 1.0,
    preserve_svg_colors: false,
    max_contours: 128,
    show_svg_artwork: false,
  },
  linear_wave: {
    name: 'Linear Wave',
    svg_path_or_doc: `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="20" viewBox="0 0 100 20">\n  <line x1="4" y1="10" x2="96" y2="10" fill="none" stroke="white" stroke-width="1.5" />\n</svg>`,
    control_points: [],
    closed: false,
    show_contour: true,
    scale: 1.1,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'stretch',
    pulse_strength: 1.0,
    preserve_svg_colors: false,
    max_contours: 128,
    show_svg_artwork: false,
  },
  star_polygon: {
    name: 'Star',
    svg_path_or_doc: `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">\n  <polygon points="50,6 62,36 95,38 69,58 78,90 50,71 22,90 31,58 5,38 38,36" fill="none" stroke="white" stroke-width="1.5" />\n</svg>`,
    control_points: [],
    closed: true,
    show_contour: true,
    scale: 0.9,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'fit',
    pulse_strength: 1.0,
    preserve_svg_colors: false,
    max_contours: 128,
    show_svg_artwork: false,
  },
  heart: {
    name: 'Heart',
    svg_path_or_doc: `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">\n  <path d="M 50 86 C 22 66 8 46 8 29 C 8 15 19 6 32 6 C 41 6 47 11 50 18 C 53 11 59 6 68 6 C 81 6 92 15 92 29 C 92 46 78 66 50 86 Z" fill="none" stroke="white" stroke-width="1.5" />\n</svg>`,
    control_points: [],
    closed: true,
    show_contour: true,
    scale: 0.85,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'fit',
    pulse_strength: 1.0,
    preserve_svg_colors: false,
    max_contours: 128,
    show_svg_artwork: false,
  },
  hexagon: {
    name: 'Hexagon',
    svg_path_or_doc: `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">\n  <polygon points="50,8 86,29 86,71 50,92 14,71 14,29" fill="none" stroke="white" stroke-width="1.5" />\n</svg>`,
    control_points: [],
    closed: true,
    show_contour: true,
    scale: 0.85,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'fit',
    pulse_strength: 1.0,
    preserve_svg_colors: false,
    max_contours: 128,
    show_svg_artwork: false,
  },
  custom_svg: {
    name: 'Custom Wave',
    svg_path_or_doc:
      'M 0.12 0.52 C 0.28 0.20, 0.44 0.80, 0.50 0.50 C 0.56 0.20, 0.72 0.80, 0.88 0.48',
    control_points: [
      [0.12, 0.52],
      [0.31, 0.3],
      [0.5, 0.5],
      [0.69, 0.7],
      [0.88, 0.48],
    ],
    closed: false,
    show_contour: true,
    scale: 1.0,
    contour_thickness: 1.0,
    rotation_deg: 0,
    aspect_mode: 'fit',
    pulse_strength: 1.0,
    preserve_svg_colors: true,
    max_contours: 128,
    show_svg_artwork: true,
  },
};

export function detectActiveShapeTemplate(
  shapeMode: ShapeMode,
  customShape: CustomShapeDef,
): ShapeMode {
  if (shapeMode !== 'custom_svg') {
    return shapeMode;
  }
  const normalized = customShape.svg_path_or_doc.trim();
  const templateModes: ShapeMode[] = [
    'radial_circle',
    'linear_wave',
    'star_polygon',
    'heart',
    'hexagon',
  ];
  for (const mode of templateModes) {
    if (normalized === BUILTIN_SVG_TEMPLATES[mode].svg_path_or_doc.trim()) {
      return mode;
    }
  }
  return 'custom_svg';
}

export function rgbToHex([r, g, b]: [number, number, number]): string {
  const toByte = (v: number) =>
    Math.round(Math.max(0, Math.min(1, v)) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

export function rgbaToHex8([r, g, b, a]: [number, number, number, number]): string {
  const toByte = (v: number) =>
    Math.round(Math.max(0, Math.min(1, v)) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${toByte(r)}${toByte(g)}${toByte(b)}${toByte(a)}`;
}

export function hex6ToRgb(hex: string): [number, number, number] | null {
  const cleaned = hex.replace('#', '').trim();
  if (/^[0-9a-fA-F]{3}$/.test(cleaned)) {
    const r = parseInt(cleaned[0] + cleaned[0], 16) / 255;
    const g = parseInt(cleaned[1] + cleaned[1], 16) / 255;
    const b = parseInt(cleaned[2] + cleaned[2], 16) / 255;
    return [r, g, b];
  }
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    const r = parseInt(cleaned.slice(0, 2), 16) / 255;
    const g = parseInt(cleaned.slice(2, 4), 16) / 255;
    const b = parseInt(cleaned.slice(4, 6), 16) / 255;
    return [r, g, b];
  }
  return null;
}

export function hex8ToRgba(hex: string): [number, number, number, number] | null {
  const cleaned = hex.replace('#', '').trim();
  if (/^[0-9a-fA-F]{4}$/.test(cleaned)) {
    const r = parseInt(cleaned[0] + cleaned[0], 16) / 255;
    const g = parseInt(cleaned[1] + cleaned[1], 16) / 255;
    const b = parseInt(cleaned[2] + cleaned[2], 16) / 255;
    const a = parseInt(cleaned[3] + cleaned[3], 16) / 255;
    return [r, g, b, a];
  }
  if (/^[0-9a-fA-F]{8}$/.test(cleaned)) {
    const r = parseInt(cleaned.slice(0, 2), 16) / 255;
    const g = parseInt(cleaned.slice(2, 4), 16) / 255;
    const b = parseInt(cleaned.slice(4, 6), 16) / 255;
    const a = parseInt(cleaned.slice(6, 8), 16) / 255;
    return [r, g, b, a];
  }
  const rgb = hex6ToRgb(cleaned);
  return rgb ? [rgb[0], rgb[1], rgb[2], 1] : null;
}

export function hexToRgb(hex: string): [number, number, number] {
  return hex6ToRgb(hex) ?? [0.24, 0.84, 0.96];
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
