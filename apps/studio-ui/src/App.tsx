import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  AudioSourcePreference,
  AudioSourcesPayload,
  BUILTIN_SHAPES,
  DisplayMonitorItem,
  PRESET_LIST,
  ShapeMode,
  WidgetConfig,
  WidgetKind,
  WidgetProfile,
  hexToRgb,
  rgbToHex,
} from './types';
import { MonitorPicker } from './components/MonitorPicker';
import { ShapeStudioCanvas } from './components/ShapeStudioCanvas';

type ActiveTab = 'presets' | 'shapes' | 'sources';

const WIDGET_LABELS: Record<WidgetKind, string> = {
  visualizer: 'Audio Visualizer',
  playback_controls: 'Playback Controls',
  clock_info: 'Desktop Clock',
  kinetic_lyrics: 'Kinetic Lyrics',
};

const KNOWN_AUDIO_HINTS = [
  'spotify',
  'msedge',
  'chrome',
  'firefox',
  'brave',
  'opera',
  'vlc',
  'musicbee',
  'foobar2000',
  'applemusic',
  'itunes',
  'tidal',
];

export const App: React.FC = () => {
  const [tab, setTab] = useState<ActiveTab>('presets');
  const [profile, setProfile] = useState<WidgetProfile | null>(null);
  const [monitors, setMonitors] = useState<DisplayMonitorItem[]>([]);
  const [showMonitorModal, setShowMonitorModal] = useState(false);
  const [audioSources, setAudioSources] = useState<AudioSourcesPayload>({
    smtc_sessions: [],
    running_processes: [],
  });
  const [customProcessInput, setCustomProcessInput] = useState('');
  const [processFilter, setProcessFilter] = useState('');
  const [statusText, setStatusText] = useState('Loading profile...');
  const [errorText, setErrorText] = useState<string | null>(null);
  const saveTimerRef = useRef<number | null>(null);

  const loadInitial = useCallback(async () => {
    try {
      const [loadedProfile, sources, detectedMonitors, isPickerLaunch] = await Promise.all([
        invoke<WidgetProfile>('get_profile'),
        invoke<AudioSourcesPayload>('list_audio_sources'),
        invoke<DisplayMonitorItem[]>('list_monitors'),
        invoke<boolean>('is_monitor_picker_launch'),
      ]);
      setProfile(loadedProfile);
      setAudioSources(sources);
      setMonitors(detectedMonitors);
      if (isPickerLaunch || (!loadedProfile.target_monitor && detectedMonitors.length > 1)) {
        setShowMonitorModal(true);
      }
      setStatusText('Synced with desktop daemon');
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
      setStatusText('Offline preview');
    }
  }, []);

  useEffect(() => {
    void loadInitial();
  }, [loadInitial]);

  const persistProfile = useCallback(async (next: WidgetProfile) => {
    setStatusText('Syncing...');
    try {
      await invoke('save_profile_cmd', { profile: next });
      setStatusText('Synced with desktop daemon');
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
      setStatusText('Save failed');
    }
  }, []);

  const updateProfile = useCallback(
    (updater: (prev: WidgetProfile) => WidgetProfile, immediate = false) => {
      setProfile((prev) => {
        if (!prev) return prev;
        const next = updater(prev);
        if (saveTimerRef.current !== null) {
          window.clearTimeout(saveTimerRef.current);
        }
        if (immediate) {
          void persistProfile(next);
        } else {
          saveTimerRef.current = window.setTimeout(() => {
            void persistProfile(next);
          }, 160);
        }
        return next;
      });
    },
    [persistProfile],
  );

  const handleApplyPreset = async (name: string) => {
    try {
      const next = await invoke<WidgetProfile>('apply_preset', { name });
      setProfile(next);
      setStatusText(`Preset "${name}" applied`);
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleRefreshSources = async () => {
    try {
      const sources = await invoke<AudioSourcesPayload>('list_audio_sources');
      setAudioSources(sources);
      setStatusText('Refreshed audio sessions');
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const visWidget = useMemo(
    () => profile?.widgets.find((w) => w.kind === 'visualizer') ?? null,
    [profile],
  );

  const lyricsWidget = useMemo(
    () => profile?.widgets.find((w) => w.kind === 'kinetic_lyrics') ?? null,
    [profile],
  );

  const prioritizedProcesses = useMemo(() => {
    const query = processFilter.trim().toLowerCase();
    const list = audioSources.running_processes.filter((name) =>
      query ? name.toLowerCase().includes(query) : true,
    );
    return [...list].sort((a, b) => {
      const aKnown = KNOWN_AUDIO_HINTS.some((k) => a.toLowerCase().includes(k));
      const bKnown = KNOWN_AUDIO_HINTS.some((k) => b.toLowerCase().includes(k));
      if (aKnown !== bKnown) return aKnown ? -1 : 1;
      return a.localeCompare(b);
    });
  }, [audioSources.running_processes, processFilter]);

  const updateWidget = (kind: WidgetKind, patcher: (w: WidgetConfig) => WidgetConfig, immediate = false) => {
    updateProfile(
      (prev) => ({
        ...prev,
        widgets: prev.widgets.map((w) => (w.kind === kind ? patcher(w) : w)),
      }),
      immediate,
    );
  };

  const primaryHex = visWidget ? rgbToHex(visWidget.style.primary_color) : '#3dd6f5';
  const secondaryHex = visWidget ? rgbToHex(visWidget.style.secondary_color) : '#c7faeb';

  return (
    <div className="studio-shell">
      <aside className="studio-sidebar">
        <div className="brand-block">
          <div className="brand-mark" aria-hidden="true">
            <span />
            <span />
            <span />
          </div>
          <div>
            <h1>Musicrobo Studio</h1>
            <p>Desktop Overlay Console</p>
          </div>
        </div>

        <nav className="nav-list" aria-label="Studio Sections">
          <button
            type="button"
            className={tab === 'presets' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('presets')}
          >
            Presets &amp; Widgets
          </button>
          <button
            type="button"
            className={tab === 'shapes' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('shapes')}
          >
            Shape Studio
          </button>
          <button
            type="button"
            className={tab === 'sources' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('sources')}
          >
            Audio Sources
          </button>
        </nav>

        <div className="sidebar-footer">
          <div className="sync-pill">
            <span className="sync-dot" />
            <span>{statusText}</span>
          </div>
          <p className="memory-note">
            Closing Studio unloads this window completely with zero background RAM overhead.
          </p>
        </div>
      </aside>

      <main className="studio-main">
        {errorText && (
          <div className="error-banner" role="alert">
            <span>{errorText}</span>
            <button type="button" onClick={() => setErrorText(null)}>
              Dismiss
            </button>
          </div>
        )}

        {!profile ? (
          <div className="loading-state">Reading desktop profile...</div>
        ) : (
          <>
            {tab === 'presets' && (
              <div className="panel-stack">
                <section className="card">
                  <div className="card-header">
                    <div>
                      <h2>Target Display Monitor</h2>
                      <p>Choose which monitor hosts the Musicrobo desktop overlay.</p>
                    </div>
                    <button
                      type="button"
                      className="btn-subtle"
                      onClick={() => {
                        void invoke<DisplayMonitorItem[]>('list_monitors')
                          .then(setMonitors)
                          .catch((err) => setErrorText(String(err)));
                      }}
                    >
                      Detect Displays
                    </button>
                  </div>
                  <MonitorPicker
                    monitors={monitors}
                    selectedId={profile.target_monitor}
                    onSelect={(monitorId) =>
                      updateProfile(
                        (prev) => ({ ...prev, target_monitor: monitorId }),
                        true,
                      )
                    }
                  />
                  <div className="fps-row">
                    <label className="slider-row" style={{ flex: '1 1 260px' }}>
                      <div className="slider-meta">
                        <span>Frame Rate Cap (GPU / DWM Budget)</span>
                        <span className="mono">{profile.max_fps ?? 30} FPS</span>
                      </div>
                      <input
                        type="range"
                        min={5}
                        max={60}
                        step={5}
                        value={profile.max_fps ?? 30}
                        onChange={(e) =>
                          updateProfile((prev) => ({
                            ...prev,
                            max_fps: parseInt(e.target.value, 10),
                          }))
                        }
                      />
                    </label>
                    <div className="segmented" aria-label="Render Resolution Scale">
                      {[
                        { scale: 0.5, label: '50% Res (Low DWM)' },
                        { scale: 0.75, label: '75% Res' },
                        { scale: 1.0, label: '100% Native' },
                      ].map((opt) => (
                        <button
                          key={opt.scale}
                          type="button"
                          className={
                            Math.abs((profile.render_scale ?? 1.0) - opt.scale) < 0.05
                              ? 'active'
                              : ''
                          }
                          onClick={() =>
                            updateProfile(
                              (prev) => ({ ...prev, render_scale: opt.scale }),
                              true,
                            )
                          }
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>
                </section>

                <section className="card">
                  <div className="card-header">
                    <div>
                      <h2>Curated Presets</h2>
                      <p>Instant layout, shape geometry, and glow palette profiles.</p>
                    </div>
                  </div>
                  <div className="preset-grid">
                    {PRESET_LIST.map((preset) => {
                      const active = profile.profile_name === preset.name;
                      return (
                        <button
                          key={preset.name}
                          type="button"
                          className={active ? 'preset-card active' : 'preset-card'}
                          onClick={() => void handleApplyPreset(preset.name)}
                        >
                          <strong>{preset.name}</strong>
                          <span>{preset.subtitle}</span>
                        </button>
                      );
                    })}
                  </div>
                </section>

                {visWidget && (
                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>Visualizer Tuning &amp; Palette</h2>
                        <p>Adjust reactivity, bloom intensity, and album art colors.</p>
                      </div>
                      <div className="segmented">
                        <button
                          type="button"
                          className={visWidget.style.palette_mode === 'album_art' ? 'active' : ''}
                          onClick={() =>
                            updateWidget(
                              'visualizer',
                              (w) => ({
                                ...w,
                                style: { ...w.style, palette_mode: 'album_art' },
                              }),
                              true,
                            )
                          }
                        >
                          Album Art
                        </button>
                        <button
                          type="button"
                          className={visWidget.style.palette_mode === 'custom' ? 'active' : ''}
                          onClick={() =>
                            updateWidget(
                              'visualizer',
                              (w) => ({
                                ...w,
                                style: { ...w.style, palette_mode: 'custom' },
                              }),
                              true,
                            )
                          }
                        >
                          Custom Colors
                        </button>
                      </div>
                    </div>

                    <div className="controls-grid">
                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Audio Sensitivity</span>
                          <span className="mono">{visWidget.style.sensitivity.toFixed(2)}x</span>
                        </div>
                        <input
                          type="range"
                          min={0.4}
                          max={2.8}
                          step={0.05}
                          value={visWidget.style.sensitivity}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: { ...w.style, sensitivity: parseFloat(e.target.value) },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Glow Intensity</span>
                          <span className="mono">{visWidget.style.glow_intensity.toFixed(2)}</span>
                        </div>
                        <input
                          type="range"
                          min={0.0}
                          max={1.5}
                          step={0.05}
                          value={visWidget.style.glow_intensity}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: { ...w.style, glow_intensity: parseFloat(e.target.value) },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Core Radius Ratio</span>
                          <span className="mono">
                            {visWidget.style.inner_radius_ratio.toFixed(2)}
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0.2}
                          max={0.62}
                          step={0.02}
                          value={visWidget.style.inner_radius_ratio}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: {
                                ...w.style,
                                inner_radius_ratio: parseFloat(e.target.value),
                              },
                            }))
                          }
                        />
                      </label>

                      <div className="color-pickers">
                        <label className="color-chip">
                          <span>Primary</span>
                          <input
                            type="color"
                            value={primaryHex}
                            onChange={(e) =>
                              updateWidget('visualizer', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  palette_mode: 'custom',
                                  primary_color: hexToRgb(e.target.value),
                                },
                              }))
                            }
                          />
                        </label>
                        <label className="color-chip">
                          <span>Secondary</span>
                          <input
                            type="color"
                            value={secondaryHex}
                            onChange={(e) =>
                              updateWidget('visualizer', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  palette_mode: 'custom',
                                  secondary_color: hexToRgb(e.target.value),
                                },
                              }))
                            }
                          />
                        </label>
                      </div>
                    </div>

                    <div className="toggle-row">
                      <label className="checkbox-pill">
                        <input
                          type="checkbox"
                          checked={visWidget.style.show_album_art}
                          onChange={(e) =>
                            updateWidget(
                              'visualizer',
                              (w) => ({
                                ...w,
                                style: { ...w.style, show_album_art: e.target.checked },
                              }),
                              true,
                            )
                          }
                        />
                        <span>Show Center Album Art</span>
                      </label>
                      <label className="checkbox-pill">
                        <input
                          type="checkbox"
                          checked={visWidget.style.spin_album_art}
                          onChange={(e) =>
                            updateWidget(
                              'visualizer',
                              (w) => ({
                                ...w,
                                style: { ...w.style, spin_album_art: e.target.checked },
                              }),
                              true,
                            )
                          }
                        />
                        <span>Spin Vinyl Cover</span>
                      </label>
                    </div>
                  </section>
                )}

                <section className="card split-two">
                  <div>
                    <div className="card-header">
                      <div>
                        <h2>Desktop Widgets</h2>
                        <p>Toggle active modules or drag them on desktop via Ctrl+Shift+E.</p>
                      </div>
                    </div>
                    <div className="widget-toggles">
                      {profile.widgets.map((widget) => (
                        <label key={widget.id} className="widget-toggle-item">
                          <span>{WIDGET_LABELS[widget.kind]}</span>
                          <input
                            type="checkbox"
                            checked={widget.visible}
                            onChange={(e) =>
                              updateWidget(
                                widget.kind,
                                (w) => ({ ...w, visible: e.target.checked }),
                                true,
                              )
                            }
                          />
                        </label>
                      ))}
                    </div>
                  </div>

                  {lyricsWidget && (
                    <div>
                      <div className="card-header">
                        <div>
                          <h2>Kinetic Lyrics Timing</h2>
                          <p>Fine-tune scale and sync offset against your media player.</p>
                        </div>
                        <button
                          type="button"
                          className="btn-subtle"
                          onClick={() => {
                            void invoke<number>('clear_lyrics_cache')
                              .then((count) => {
                                setStatusText(`Cleared ${count} cached lyrics`);
                                setErrorText(null);
                              })
                              .catch((err) => setErrorText(String(err)));
                          }}
                        >
                          Clear Cache
                        </button>
                      </div>
                      <div className="lyrics-controls">
                        <label className="slider-row">
                          <div className="slider-meta">
                            <span>Base Font Size</span>
                            <span className="mono">{lyricsWidget.style.lyrics_font_size.toFixed(0)} px</span>
                          </div>
                          <input
                            type="range"
                            min={16}
                            max={48}
                            step={1}
                            value={lyricsWidget.style.lyrics_font_size}
                            onChange={(e) =>
                              updateWidget('kinetic_lyrics', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  lyrics_font_size: parseFloat(e.target.value),
                                },
                              }))
                            }
                          />
                        </label>

                        <label className="slider-row">
                          <div className="slider-meta">
                            <span>Emphasis Scale</span>
                            <span className="mono">
                              {lyricsWidget.style.lyrics_emphasis_scale.toFixed(2)}x
                            </span>
                          </div>
                          <input
                            type="range"
                            min={1.1}
                            max={2.4}
                            step={0.05}
                            value={lyricsWidget.style.lyrics_emphasis_scale}
                            onChange={(e) =>
                              updateWidget('kinetic_lyrics', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  lyrics_emphasis_scale: parseFloat(e.target.value),
                                },
                              }))
                            }
                          />
                        </label>

                        <div className="offset-bar">
                          <span>Sync Offset</span>
                          <div className="offset-buttons">
                            <button
                              type="button"
                              className="btn-subtle"
                              onClick={() =>
                                updateWidget(
                                  'kinetic_lyrics',
                                  (w) => ({
                                    ...w,
                                    style: {
                                      ...w.style,
                                      lyrics_offset_ms: Math.max(
                                        -5000,
                                        w.style.lyrics_offset_ms - 100,
                                      ),
                                    },
                                  }),
                                  true,
                                )
                              }
                            >
                              -100 ms
                            </button>
                            <span className="mono">{lyricsWidget.style.lyrics_offset_ms} ms</span>
                            <button
                              type="button"
                              className="btn-subtle"
                              onClick={() =>
                                updateWidget(
                                  'kinetic_lyrics',
                                  (w) => ({
                                    ...w,
                                    style: {
                                      ...w.style,
                                      lyrics_offset_ms: Math.min(
                                        5000,
                                        w.style.lyrics_offset_ms + 100,
                                      ),
                                    },
                                  }),
                                  true,
                                )
                              }
                            >
                              +100 ms
                            </button>
                          </div>
                        </div>

                        <div className="offset-bar">
                          <span>Line-Synced LRC Reveal</span>
                          <div className="segmented">
                            <button
                              type="button"
                              className={
                                (lyricsWidget.style.lyrics_reveal_mode ?? 'paced_words') ===
                                'paced_words'
                                  ? 'active'
                                  : ''
                              }
                              onClick={() =>
                                updateWidget(
                                  'kinetic_lyrics',
                                  (w) => ({
                                    ...w,
                                    style: { ...w.style, lyrics_reveal_mode: 'paced_words' },
                                  }),
                                  true,
                                )
                              }
                            >
                              Paced Words
                            </button>
                            <button
                              type="button"
                              className={
                                lyricsWidget.style.lyrics_reveal_mode === 'instant_line'
                                  ? 'active'
                                  : ''
                              }
                              onClick={() =>
                                updateWidget(
                                  'kinetic_lyrics',
                                  (w) => ({
                                    ...w,
                                    style: { ...w.style, lyrics_reveal_mode: 'instant_line' },
                                  }),
                                  true,
                                )
                              }
                            >
                              Instant Line
                            </button>
                          </div>
                        </div>
                      </div>
                    </div>
                  )}
                </section>
              </div>
            )}

            {tab === 'shapes' && visWidget && (
              <div className="panel-stack">
                <section className="card">
                  <div className="card-header">
                    <div>
                      <h2>Visualizer Geometry</h2>
                      <p>Switch between parametric shapes or sculpt a custom Bezier/SVG path.</p>
                    </div>
                  </div>
                  <div className="shape-mode-grid">
                    {BUILTIN_SHAPES.map((item) => {
                      const active = visWidget.style.shape_mode === item.mode;
                      return (
                        <button
                          key={item.mode}
                          type="button"
                          className={active ? 'shape-pill active' : 'shape-pill'}
                          onClick={() =>
                            updateWidget(
                              'visualizer',
                              (w) => ({
                                ...w,
                                style: { ...w.style, shape_mode: item.mode as ShapeMode },
                              }),
                              true,
                            )
                          }
                        >
                          <strong>{item.label}</strong>
                          <span>{item.hint}</span>
                        </button>
                      );
                    })}
                  </div>
                </section>

                <section className="card">
                  <div className="card-header">
                    <div>
                      <h2>Interactive Bezier &amp; SVG Studio</h2>
                      <p>Drag control points or drop any `.svg` vector file to extrude spectrum bars along its path.</p>
                    </div>
                    <button
                      type="button"
                      className="btn-primary"
                      onClick={() =>
                        updateWidget(
                          'visualizer',
                          (w) => ({
                            ...w,
                            style: { ...w.style, shape_mode: 'custom_svg' },
                          }),
                          true,
                        )
                      }
                    >
                      Activate Custom Shape
                    </button>
                  </div>

                  <ShapeStudioCanvas
                    customShape={visWidget.style.custom_shape}
                    primaryHex={primaryHex}
                    secondaryHex={secondaryHex}
                    onError={(msg) => setErrorText(msg)}
                    onChange={(nextCustom) =>
                      updateWidget('visualizer', (w) => ({
                        ...w,
                        style: {
                          ...w.style,
                          shape_mode: 'custom_svg',
                          custom_shape: nextCustom,
                        },
                      }))
                    }
                  />
                </section>
              </div>
            )}

            {tab === 'sources' && (
              <div className="panel-stack">
                <section className="card">
                  <div className="card-header">
                    <div>
                      <h2>WASAPI Audio Capture Source</h2>
                      <p>Choose automatic active player tracking or lock spectrum capture to one app.</p>
                    </div>
                    <button type="button" className="btn-subtle" onClick={() => void handleRefreshSources()}>
                      Refresh Sessions
                    </button>
                  </div>

                  <div className="source-modes">
                    <button
                      type="button"
                      className={
                        profile.audio_source.mode === 'auto_active_smtc'
                          ? 'source-card active'
                          : 'source-card'
                      }
                      onClick={() =>
                        updateProfile(
                          (prev) => ({
                            ...prev,
                            audio_source: { mode: 'auto_active_smtc' },
                          }),
                          true,
                        )
                      }
                    >
                      <strong>Auto Active Player (Recommended)</strong>
                      <span>Follows whichever SMTC player is currently playing audio.</span>
                    </button>

                    <button
                      type="button"
                      className={
                        profile.audio_source.mode === 'system_default'
                          ? 'source-card active'
                          : 'source-card'
                      }
                      onClick={() =>
                        updateProfile(
                          (prev) => ({
                            ...prev,
                            audio_source: { mode: 'system_default' },
                          }),
                          true,
                        )
                      }
                    >
                      <strong>System Default Render Loopback</strong>
                      <span>Captures all desktop sound output across every app.</span>
                    </button>
                  </div>
                </section>

                <section className="card split-two">
                  <div>
                    <div className="card-header">
                      <div>
                        <h2>Active OS Media Sessions</h2>
                        <p>Detected via Windows SMTC.</p>
                      </div>
                    </div>
                    {audioSources.smtc_sessions.length === 0 ? (
                      <p className="muted-note">No active SMTC media session detected right now.</p>
                    ) : (
                      <div className="session-list">
                        {audioSources.smtc_sessions.map((sess) => {
                          const bound =
                            profile.audio_source.mode === 'process_name' &&
                            profile.audio_source.process.toLowerCase() === sess.app_id.toLowerCase();
                          return (
                            <button
                              key={`${sess.app_id}-${sess.title}`}
                              type="button"
                              className={bound ? 'session-item active' : 'session-item'}
                              onClick={() =>
                                updateProfile(
                                  (prev) => ({
                                    ...prev,
                                    audio_source: {
                                      mode: 'process_name',
                                      process: sess.app_id,
                                    },
                                  }),
                                  true,
                                )
                              }
                            >
                              <div>
                                <strong>{sess.title || sess.app_id}</strong>
                                <span>
                                  {sess.artist ? `${sess.artist} · ` : ''}
                                  {sess.app_id}
                                </span>
                              </div>
                              <span className={sess.is_playing ? 'badge playing' : 'badge'}>
                                {sess.is_playing ? 'Playing' : 'Paused'}
                              </span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>

                  <div>
                    <div className="card-header">
                      <div>
                        <h2>Lock to Specific Process</h2>
                        <p>Bind WASAPI Process Tree Loopback to a running executable.</p>
                      </div>
                    </div>

                    <div className="custom-proc-form">
                      <input
                        type="text"
                        placeholder="Filter running processes or enter e.g. Spotify.exe..."
                        value={processFilter}
                        onChange={(e) => {
                          setProcessFilter(e.target.value);
                          setCustomProcessInput(e.target.value);
                        }}
                      />
                      <button
                        type="button"
                        className="btn-primary"
                        disabled={!customProcessInput.trim()}
                        onClick={() =>
                          updateProfile(
                            (prev) => ({
                              ...prev,
                              audio_source: {
                                mode: 'process_name',
                                process: customProcessInput.trim(),
                              } as AudioSourcePreference,
                            }),
                            true,
                          )
                        }
                      >
                        Lock Process
                      </button>
                    </div>

                    <div className="process-chips">
                      {prioritizedProcesses.slice(0, 28).map((proc) => {
                        const active =
                          profile.audio_source.mode === 'process_name' &&
                          profile.audio_source.process.toLowerCase() === proc.toLowerCase();
                        return (
                          <button
                            key={proc}
                            type="button"
                            className={active ? 'proc-chip active' : 'proc-chip'}
                            onClick={() =>
                              updateProfile(
                                (prev) => ({
                                  ...prev,
                                  audio_source: { mode: 'process_name', process: proc },
                                }),
                                true,
                              )
                            }
                          >
                            {proc}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </section>
              </div>
            )}
          </>
        )}
      </main>

      {showMonitorModal && profile && (
        <div className="modal-backdrop" role="dialog" aria-modal="true">
          <div className="modal-card">
            <div className="card-header">
              <div>
                <h2>Choose Desktop Monitor</h2>
                <p>
                  Multiple displays were detected. Select which monitor should render your Musicrobo
                  desktop overlay. You can change this anytime in Presets &amp; Widgets.
                </p>
              </div>
            </div>

            <MonitorPicker
              monitors={monitors}
              selectedId={profile.target_monitor}
              onSelect={(monitorId) =>
                updateProfile((prev) => ({ ...prev, target_monitor: monitorId }), true)
              }
            />

            <div className="modal-actions">
              <button
                type="button"
                className="btn-subtle"
                onClick={() => {
                  if (!profile.target_monitor && monitors.length > 0) {
                    const fallback = monitors.find((m) => m.is_primary) ?? monitors[0];
                    updateProfile((prev) => ({ ...prev, target_monitor: fallback.id }), true);
                  }
                  setShowMonitorModal(false);
                }}
              >
                Continue to Studio
              </button>
              <button
                type="button"
                className="btn-primary"
                onClick={() => {
                  const chosen =
                    profile.target_monitor ??
                    (monitors.find((m) => m.is_primary) ?? monitors[0])?.id ??
                    null;
                  const nextProfile = { ...profile, target_monitor: chosen };
                  void persistProfile(nextProfile).finally(() => {
                    void getCurrentWindow()
                      .close()
                      .catch(() => window.close());
                  });
                }}
              >
                Use Selected Monitor &amp; Close
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
