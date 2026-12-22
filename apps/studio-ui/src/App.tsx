import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  AudioSourcePreference,
  AudioSourcesPayload,
  BAR_DIRECTION_OPTIONS,
  BAR_SHAPE_OPTIONS,
  BUILTIN_SHAPES,
  BUILTIN_SVG_TEMPLATES,
  ControlsAccentMode,
  ControlsThemeMode,
  DisplayMonitorItem,
  LyricsProviderMode,
  RuntimeSyncState,
  ShapeAspectMode,
  ShapeMode,
  SvgComplexityReport,
  UpdateInfo,
  UserPresetMeta,
  WidgetConfig,
  WidgetKind,
  WidgetProfile,
  detectActiveShapeTemplate,
  rgbToHex,
} from './types';
import { HexColorPicker } from './components/HexColorPicker';
import { MonitorPicker } from './components/MonitorPicker';
import { OnboardingWizard } from './components/OnboardingWizard';
import { ShapeStudioCanvas } from './components/ShapeStudioCanvas';
import { StyleScriptEditor } from './components/StyleScriptEditor';
import {
  AudioLinesIcon,
  BezierIcon,
  CheckIcon,
  CodeIcon,
  LockIcon,
  MusicroboLogo,
  PencilIcon,
  PlusIcon,
  PresetSpecimen,
  RefreshIcon,
  RotateCcwIcon,
  ShapeGlyph,
  SlidersIcon,
  StarIcon,
  TrashIcon,
  XIcon,
} from './components/Icons';

type ActiveTab = 'presets' | 'shapes' | 'scripts' | 'sources';

const TAB_TITLES: Record<ActiveTab, string> = {
  presets: 'Presets & widgets',
  shapes: 'Shape studio',
  scripts: 'Style scripts',
  sources: 'Audio sources',
};

const WIDGET_LABELS: Record<WidgetKind, string> = {
  visualizer: 'Audio visualizer',
  playback_controls: 'Playback controls',
  clock_info: 'Desktop clock',
  kinetic_lyrics: 'Kinetic lyrics',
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
  const [showOnboarding, setShowOnboarding] = useState(false);
  const [runOnStartup, setRunOnStartup] = useState(false);
  const [appVersion, setAppVersion] = useState('');
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [audioSources, setAudioSources] = useState<AudioSourcesPayload>({
    smtc_sessions: [],
    running_processes: [],
  });
  const [customProcessInput, setCustomProcessInput] = useState('');
  const [processFilter, setProcessFilter] = useState('');
  const [userPresets, setUserPresets] = useState<UserPresetMeta[]>([]);
  const [newPresetName, setNewPresetName] = useState('');
  const [renamingPreset, setRenamingPreset] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const [svgReport, setSvgReport] = useState<SvgComplexityReport | null>(null);
  const [editModeActive, setEditModeActive] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const saveTimerRef = useRef<number | null>(null);
  const lastProfileMtimeRef = useRef<number>(0);

  const loadInitial = useCallback(async () => {
    try {
      const [
        loadedProfile,
        sources,
        detectedMonitors,
        isPickerLaunch,
        isOnboardingLaunch,
        startupEnabled,
        versionStr,
        savedPresets,
        syncState,
      ] = await Promise.all([
        invoke<WidgetProfile>('get_profile'),
        invoke<AudioSourcesPayload>('list_audio_sources'),
        invoke<DisplayMonitorItem[]>('list_monitors'),
        invoke<boolean>('is_monitor_picker_launch'),
        invoke<boolean>('is_onboarding_launch').catch(() => false),
        invoke<boolean>('get_run_on_startup').catch(() => false),
        invoke<string>('get_app_version').catch(() => ''),
        invoke<UserPresetMeta[]>('list_user_presets_cmd').catch(() => [] as UserPresetMeta[]),
        invoke<RuntimeSyncState>('get_runtime_sync_state').catch(
          (): RuntimeSyncState => ({ edit_mode: false, profile_mtime_ms: 0 }),
        ),
      ]);
      setProfile(loadedProfile);
      setAudioSources(sources);
      setMonitors(detectedMonitors);
      setRunOnStartup(startupEnabled);
      setAppVersion(versionStr);
      setUserPresets(savedPresets);
      setEditModeActive(syncState.edit_mode);
      lastProfileMtimeRef.current = syncState.profile_mtime_ms;
      const shouldOnboard = isOnboardingLaunch || !loadedProfile.onboarding_completed;
      if (shouldOnboard) {
        setShowOnboarding(true);
        setShowMonitorModal(false);
      } else if (isPickerLaunch) {
        setShowMonitorModal(true);
      }
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  }, []);

  useEffect(() => {
    void loadInitial();
  }, [loadInitial]);

  useEffect(() => {
    let cancelled = false;
    void invoke<UpdateInfo>('check_for_update_cmd')
      .then((info) => {
        if (!cancelled && info.update_available) {
          setUpdateInfo(info);
        }
      })
      .catch(() => {
        // Silently ignore offline or rate-limited update checks in UI.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const pollSync = async () => {
      try {
        const sync = await invoke<RuntimeSyncState>('get_runtime_sync_state');
        if (cancelled) return;
        setEditModeActive(sync.edit_mode);
        if (sync.edit_mode && saveTimerRef.current !== null) {
          window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = null;
        }
        if (
          sync.profile_mtime_ms > 0 &&
          sync.profile_mtime_ms !== lastProfileMtimeRef.current &&
          saveTimerRef.current === null
        ) {
          const fresh = await invoke<WidgetProfile>('get_profile');
          if (!cancelled) {
            lastProfileMtimeRef.current = sync.profile_mtime_ms;
            setProfile(fresh);
          }
        }
      } catch {
        // Ignore transient IPC errors during focus/teardown
      }
    };

    const intervalId = window.setInterval(() => {
      void pollSync();
    }, 350);
    const onFocus = () => {
      void pollSync();
    };
    window.addEventListener('focus', onFocus);
    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
      window.removeEventListener('focus', onFocus);
    };
  }, []);

  const persistProfile = useCallback(async (next: WidgetProfile) => {
    try {
      const mtimeMs = await invoke<number>('save_profile_cmd', { profile: next });
      if (typeof mtimeMs === 'number' && mtimeMs > 0) {
        lastProfileMtimeRef.current = mtimeMs;
      }
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  }, []);

  const updateProfile = useCallback(
    (updater: (prev: WidgetProfile) => WidgetProfile, immediate = false) => {
      if (editModeActive) {
        return;
      }
      setProfile((prev) => {
        if (!prev) return prev;
        const next = updater(prev);
        if (saveTimerRef.current !== null) {
          window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = null;
        }
        if (immediate) {
          void persistProfile(next);
        } else {
          saveTimerRef.current = window.setTimeout(() => {
            saveTimerRef.current = null;
            void persistProfile(next);
          }, 160);
        }
        return next;
      });
    },
    [editModeActive, persistProfile],
  );

  const handleRefreshSources = async () => {
    try {
      const sources = await invoke<AudioSourcesPayload>('list_audio_sources');
      setAudioSources(sources);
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

  const controlsWidget = useMemo(
    () => profile?.widgets.find((w) => w.kind === 'playback_controls') ?? null,
    [profile],
  );

  const clockWidget = useMemo(
    () => profile?.widgets.find((w) => w.kind === 'clock_info') ?? null,
    [profile],
  );

  useEffect(() => {
    if (!visWidget || visWidget.style.shape_mode !== 'custom_svg') {
      setSvgReport(null);
      return;
    }
    let cancelled = false;
    const handle = window.setTimeout(() => {
      void invoke<SvgComplexityReport>('analyze_svg_gpu_impact', {
        svgPathOrDoc: visWidget.style.custom_shape.svg_path_or_doc,
        barCount: visWidget.style.bar_count,
        maxContours: visWidget.style.custom_shape.max_contours ?? 128,
      })
        .then((report) => {
          if (!cancelled) {
            setSvgReport(report);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setSvgReport(null);
          }
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [
    visWidget?.style.shape_mode,
    visWidget?.style.custom_shape.svg_path_or_doc,
    visWidget?.style.bar_count,
    visWidget?.style.custom_shape.max_contours,
  ]);

  const refreshUserPresets = async () => {
    try {
      const list = await invoke<UserPresetMeta[]>('list_user_presets_cmd');
      setUserPresets(list);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleSaveUserPreset = async () => {
    if (editModeActive || !profile) return;
    const name = newPresetName.trim();
    if (!name) return;
    try {
      await invoke<UserPresetMeta>('save_user_preset_cmd', { name, profile });
      setNewPresetName('');
      await refreshUserPresets();
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleLoadUserPreset = async (name: string) => {
    if (editModeActive) return;
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    try {
      const loaded = await invoke<WidgetProfile>('load_user_preset_cmd', { name });
      const sync = await invoke<RuntimeSyncState>('get_runtime_sync_state').catch(() => null);
      if (sync?.profile_mtime_ms) {
        lastProfileMtimeRef.current = sync.profile_mtime_ms;
      }
      setProfile(loaded);
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleRenameUserPreset = async (oldName: string) => {
    if (editModeActive) return;
    const nextName = renameValue.trim();
    if (!nextName) return;
    try {
      await invoke<UserPresetMeta>('rename_user_preset_cmd', { oldName, newName: nextName });
      setRenamingPreset(null);
      setRenameValue('');
      await refreshUserPresets();
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleDeleteUserPreset = async (name: string) => {
    if (editModeActive) return;
    try {
      await invoke('delete_user_preset_cmd', { name });
      await refreshUserPresets();
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleRestoreDefaultPresets = async () => {
    if (editModeActive) return;
    try {
      const list = await invoke<UserPresetMeta[]>('restore_default_presets_cmd');
      setUserPresets(list);
      const defaultNames = new Set(['Cosmic Clarity', 'Minimal Wave', 'Clock Circle']);
      const targetPreset =
        profile?.profile_name && defaultNames.has(profile.profile_name)
          ? profile.profile_name
          : 'Cosmic Clarity';
      await handleLoadUserPreset(targetPreset);
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleToggleRunOnStartup = useCallback(async (enabled: boolean) => {
    try {
      const actual = await invoke<boolean>('set_run_on_startup_cmd', { enabled });
      setRunOnStartup(actual);
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  }, []);

  const handleCompleteOnboarding = useCallback(
    async (overrides?: {
      target_monitor?: string | null;
      max_fps?: number;
      render_scale?: number;
    }) => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (!profile) {
        setShowOnboarding(false);
        return;
      }
      const next: WidgetProfile = {
        ...profile,
        ...(overrides ?? {}),
        onboarding_completed: true,
      };
      setProfile(next);
      await persistProfile(next);
      setShowOnboarding(false);
    },
    [persistProfile, profile],
  );

  const handleToggleFavoritePreset = async (name: string) => {
    try {
      const list = await invoke<UserPresetMeta[]>('toggle_user_preset_favorite_cmd', { name });
      setUserPresets(list);
      setErrorText(null);
    } catch (err) {
      setErrorText(String(err));
    }
  };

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
  const activeShapeTemplate = visWidget
    ? detectActiveShapeTemplate(visWidget.style.shape_mode, visWidget.style.custom_shape)
    : 'radial_circle';
  const controlsAccent = controlsWidget?.style.controls_accent_color ?? [
    22 / 255,
    66 / 255,
    208 / 255,
  ];
  const controlsBgRgba = controlsWidget?.style.controls_bg_rgba ?? [1, 1, 1, 0.55];

  return (
    <div className="studio-shell">
      <aside className="studio-sidebar">
        <div className="brand-block">
          <MusicroboLogo className="brand-mark-svg" />
          <div>
            <h1>Musicrobo Studio</h1>
            <p>Desktop overlay console</p>
          </div>
        </div>

        <span className="nav-section-label">Workspace</span>
        <nav className="nav-list" aria-label="Studio sections">
          <button
            type="button"
            className={tab === 'presets' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('presets')}
          >
            <SlidersIcon />
            <span>Presets &amp; widgets</span>
          </button>
          <button
            type="button"
            className={tab === 'shapes' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('shapes')}
          >
            <BezierIcon />
            <span>Shape studio</span>
          </button>
          <button
            type="button"
            className={tab === 'scripts' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('scripts')}
          >
            <CodeIcon />
            <span>Style scripts</span>
          </button>
          <button
            type="button"
            className={tab === 'sources' ? 'nav-btn active' : 'nav-btn'}
            onClick={() => setTab('sources')}
          >
            <AudioLinesIcon />
            <span>Audio sources</span>
          </button>
        </nav>

        <div className="sidebar-version-footer">
          {updateInfo?.update_available && (
            <div className="sidebar-update-box">
              <span className="sidebar-update-text">
                Update found {updateInfo.current_version} &rarr; {updateInfo.latest_version}
              </span>
              <button
                type="button"
                className="sidebar-update-btn"
                onClick={() => {
                  void invoke('open_external_url', { url: updateInfo.release_url }).catch((err) =>
                    setErrorText(String(err)),
                  );
                }}
              >
                Update
              </button>
            </div>
          )}
          {appVersion && <span className="sidebar-version-text">v{appVersion}</span>}
        </div>
      </aside>

      <div className="studio-workspace">
        <header className="workspace-header">
          <h2 className="workspace-title">{TAB_TITLES[tab]}</h2>
          {profile && (
            <div className="telemetry-strip">
              <span className="telemetry-item">
                <span>Profile</span>
                <span className="telemetry-val">{profile.profile_name}</span>
              </span>
              <span className="telemetry-sep" aria-hidden="true" />
              <span className="telemetry-item">
                <span className="telemetry-val">{profile.max_fps ?? 30} FPS</span>
              </span>
              <span className="telemetry-sep" aria-hidden="true" />
              <span className="telemetry-item">
                <span className="telemetry-val">
                  {Math.round((profile.render_scale ?? 1.0) * 100)}%
                </span>
              </span>
              <span className="telemetry-sep" aria-hidden="true" />
              <span className="telemetry-item">
                <span>Desktop edit</span>
                <span className="kbd-combo">
                  <kbd>Ctrl</kbd>
                  <kbd>Shift</kbd>
                  <kbd>E</kbd>
                </span>
              </span>
            </div>
          )}
        </header>

        <main className="studio-main">
          {errorText && (
            <div className="error-banner" role="alert">
              <span>{errorText}</span>
              <button
                type="button"
                className="btn-subtle"
                onClick={() => setErrorText(null)}
              >
                <XIcon />
                <span>Dismiss</span>
              </button>
            </div>
          )}

          {!profile ? (
            <div className="loading-state">Reading desktop profile</div>
          ) : (
            <>
              {editModeActive && (
                <div className="edit-lock-banner" role="status">
                  <LockIcon />
                  <div>
                    <strong>Desktop Edit Mode is active</strong>
                    <span>
                      Style and preset controls are locked while dragging or resizing widgets.
                      Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> or <kbd>Esc</kbd> on your
                      desktop to lock the layout and unlock Studio.
                    </span>
                  </div>
                </div>
              )}
              <fieldset
                className={editModeActive ? 'edit-lock-fieldset locked' : 'edit-lock-fieldset'}
                disabled={editModeActive}
              >
                {tab === 'presets' && (
                <div key="presets" className="panel-stack">
                  <div className="grid-display-perf">
                    <section className="card">
                      <div className="card-header">
                        <div>
                          <h2>Target display</h2>
                          <p>Monitor hosting the desktop overlay</p>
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
                          <RefreshIcon />
                          <span>Detect</span>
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
                    </section>

                    <section className="card">
                      <div className="card-header">
                        <div>
                          <h2>Performance budget</h2>
                          <p>GPU frame pacing and render resolution</p>
                        </div>
                      </div>
                      <div className="perf-stack">
                        <label className="slider-row">
                          <div className="slider-meta">
                            <span>Frame rate cap</span>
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

                        <hr className="card-divider" />

                        <div className="perf-field">
                          <span>Render resolution</span>
                          <div className="segmented" aria-label="Render resolution scale">
                            {[
                              { scale: 0.5, label: '50% scale' },
                              { scale: 0.75, label: '75% scale' },
                              { scale: 1.0, label: '100% native' },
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
                      </div>
                    </section>
                  </div>

                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>Presets</h2>
                        <p>Apply, save, rename, or delete widget presets</p>
                      </div>
                      <button
                        type="button"
                        className="btn-subtle"
                        onClick={() => void handleRestoreDefaultPresets()}
                      >
                        <RotateCcwIcon />
                        <span>Restore defaults</span>
                      </button>
                    </div>
                    <div className="custom-proc-form">
                      <input
                        type="text"
                        placeholder="Preset name"
                        value={newPresetName}
                        onChange={(e) => setNewPresetName(e.target.value)}
                      />
                      <button
                        type="button"
                        className="btn-primary"
                        disabled={!newPresetName.trim()}
                        onClick={() => void handleSaveUserPreset()}
                      >
                        <PlusIcon />
                        <span>Save</span>
                      </button>
                    </div>
                    {userPresets.length === 0 ? (
                      <p className="muted-note">No presets yet</p>
                    ) : (
                      <div className="user-preset-list">
                        {userPresets.map((up) => {
                          const active = profile.profile_name === up.name;
                          return (
                            <div
                              key={up.file_stem}
                              className={active ? 'user-preset-row active' : 'user-preset-row'}
                            >
                              {renamingPreset === up.name ? (
                                <div className="user-preset-rename">
                                  <input
                                    type="text"
                                    value={renameValue}
                                    onChange={(e) => setRenameValue(e.target.value)}
                                  />
                                  <button
                                    type="button"
                                    className="btn-primary"
                                    onClick={() => void handleRenameUserPreset(up.name)}
                                  >
                                    Save
                                  </button>
                                  <button
                                    type="button"
                                    className="btn-subtle"
                                    onClick={() => {
                                      setRenamingPreset(null);
                                      setRenameValue('');
                                    }}
                                  >
                                    Cancel
                                  </button>
                                </div>
                              ) : (
                                <>
                                  <div className="user-preset-info">
                                    <PresetSpecimen name={up.name} />
                                    <strong>{up.name}</strong>
                                    {active && <span className="active-dot" aria-label="Active" />}
                                  </div>
                                  <div className="user-preset-actions">
                                    <button
                                      type="button"
                                      className={up.favorite ? 'btn-fav btn-icon active' : 'btn-fav btn-icon'}
                                      aria-label={up.favorite ? `Unfavorite ${up.name}` : `Favorite ${up.name}`}
                                      title={up.favorite ? 'Remove from favorites' : 'Pin to favorites'}
                                      onClick={() => void handleToggleFavoritePreset(up.name)}
                                    >
                                      <StarIcon filled={up.favorite} />
                                    </button>
                                    <button
                                      type="button"
                                      className="btn-subtle"
                                      onClick={() => void handleLoadUserPreset(up.name)}
                                    >
                                      Apply
                                    </button>
                                    <button
                                      type="button"
                                      className="btn-subtle btn-icon"
                                      aria-label={`Rename ${up.name}`}
                                      onClick={() => {
                                        setRenamingPreset(up.name);
                                        setRenameValue(up.name);
                                      }}
                                    >
                                      <PencilIcon />
                                    </button>
                                    <button
                                      type="button"
                                      className="btn-danger-ghost btn-icon"
                                      aria-label={`Delete ${up.name}`}
                                      onClick={() => void handleDeleteUserPreset(up.name)}
                                    >
                                      <TrashIcon />
                                    </button>
                                  </div>
                                </>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </section>

                  {visWidget && (
                    <section className="card">
                      <div className="card-header">
                        <div>
                          <h2>Visualizer tuning</h2>
                          <p>Audio gain, glow falloff, core size, and spectrum palette</p>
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
                            Album art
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
                            Custom colors
                          </button>
                        </div>
                      </div>

                      <div className="controls-grid">
                        <label className="slider-row">
                          <div className="slider-meta">
                            <span>Audio sensitivity</span>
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
                            <span>Glow intensity</span>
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
                            <span>Core radius ratio</span>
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
                          <HexColorPicker
                            label="Primary"
                            color={visWidget.style.primary_color}
                            allowAlpha={false}
                            onChange={([r, g, b]) =>
                              updateWidget('visualizer', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  palette_mode: 'custom',
                                  primary_color: [r, g, b],
                                },
                              }))
                            }
                          />
                          <HexColorPicker
                            label="Secondary"
                            color={visWidget.style.secondary_color}
                            allowAlpha={false}
                            onChange={([r, g, b]) =>
                              updateWidget('visualizer', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  palette_mode: 'custom',
                                  secondary_color: [r, g, b],
                                },
                              }))
                            }
                          />
                        </div>
                      </div>

                      <div className="toggle-row">
                        <label className="toggle-switch">
                          <span>Center album art</span>
                          <span className="toggle-switch-control">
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
                            <span className="toggle-track">
                              <span className="toggle-thumb" />
                            </span>
                          </span>
                        </label>

                        <label className="toggle-switch">
                          <span>Spin vinyl cover</span>
                          <span className="toggle-switch-control">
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
                            <span className="toggle-track">
                              <span className="toggle-thumb" />
                            </span>
                          </span>
                        </label>
                      </div>
                    </section>
                  )}

                  {controlsWidget && (
                    <section className="card">
                      <div className="card-header">
                        <div>
                          <h2>Playback controls</h2>
                          <p>Frosted glass theme, main accent color, and bar visibility</p>
                        </div>
                        <div className="segmented" aria-label="Playback controls theme">
                          {(
                            [
                              { value: 'system', label: 'System' },
                              { value: 'light', label: 'Light' },
                              { value: 'dark', label: 'Dark' },
                            ] as { value: ControlsThemeMode; label: string }[]
                          ).map((opt) => (
                            <button
                              key={opt.value}
                              type="button"
                              className={
                                (controlsWidget.style.controls_theme ?? 'system') === opt.value
                                  ? 'active'
                                  : ''
                              }
                              onClick={() =>
                                updateWidget(
                                  'playback_controls',
                                  (w) => {
                                    const prevBg = w.style.controls_bg_rgba ?? [1, 1, 1, 0.55];
                                    const presetRgb: [number, number, number] =
                                      opt.value === 'dark'
                                        ? [18 / 255, 23 / 255, 36 / 255]
                                        : [1, 1, 1];
                                    return {
                                      ...w,
                                      style: {
                                        ...w.style,
                                        controls_theme: opt.value,
                                        controls_use_custom_bg: false,
                                        controls_bg_rgba: [
                                          presetRgb[0],
                                          presetRgb[1],
                                          presetRgb[2],
                                          prevBg[3],
                                        ],
                                      },
                                    };
                                  },
                                  true,
                                )
                              }
                            >
                              {opt.label}
                            </button>
                          ))}
                        </div>
                      </div>

                      <div className="controls-grid">
                        <div className="perf-field">
                          <span>Main color source</span>
                          <div className="segmented" aria-label="Playback controls accent source">
                            {(
                              [
                                { value: 'custom', label: 'Custom HEX' },
                                { value: 'wallpaper', label: 'Wallpaper' },
                              ] as { value: ControlsAccentMode; label: string }[]
                            ).map((opt) => (
                              <button
                                key={opt.value}
                                type="button"
                                className={
                                  (controlsWidget.style.controls_accent_mode ?? 'custom') ===
                                  opt.value
                                    ? 'active'
                                    : ''
                                }
                                onClick={() =>
                                  updateWidget(
                                    'playback_controls',
                                    (w) => ({
                                      ...w,
                                      style: { ...w.style, controls_accent_mode: opt.value },
                                    }),
                                    true,
                                  )
                                }
                              >
                                {opt.label}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="color-pickers controls-rgb-row">
                          <HexColorPicker
                            label="Background"
                            color={controlsBgRgba}
                            allowAlpha
                            onChange={(next) => {
                              const rgbChanged =
                                Math.abs(next[0] - controlsBgRgba[0]) > 0.002 ||
                                Math.abs(next[1] - controlsBgRgba[1]) > 0.002 ||
                                Math.abs(next[2] - controlsBgRgba[2]) > 0.002;
                              updateWidget('playback_controls', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  controls_use_custom_bg: rgbChanged
                                    ? true
                                    : (w.style.controls_use_custom_bg ?? false),
                                  controls_bg_rgba: next,
                                },
                              }));
                            }}
                          />
                          <HexColorPicker
                            label="Main color"
                            color={controlsAccent}
                            allowAlpha={false}
                            onChange={([r, g, b]) =>
                              updateWidget('playback_controls', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  controls_accent_mode: 'custom',
                                  controls_accent_color: [r, g, b],
                                },
                              }))
                            }
                          />
                        </div>
                      </div>

                      {(controlsWidget.style.controls_accent_mode ?? 'custom') === 'wallpaper' && (
                        <p className="muted-note">
                          Using dominant color extracted from your active desktop wallpaper.
                        </p>
                      )}

                      <div className="toggle-row">
                        <label className="toggle-switch">
                          <span>Show progress bar</span>
                          <span className="toggle-switch-control">
                            <input
                              type="checkbox"
                              checked={controlsWidget.style.show_progress_bar}
                              onChange={(e) =>
                                updateWidget(
                                  'playback_controls',
                                  (w) => ({
                                    ...w,
                                    style: { ...w.style, show_progress_bar: e.target.checked },
                                  }),
                                  true,
                                )
                              }
                            />
                            <span className="toggle-track">
                              <span className="toggle-thumb" />
                            </span>
                          </span>
                        </label>

                        <label className="toggle-switch">
                          <span>Show timer</span>
                          <span className="toggle-switch-control">
                            <input
                              type="checkbox"
                              checked={controlsWidget.style.show_timer}
                              onChange={(e) =>
                                updateWidget(
                                  'playback_controls',
                                  (w) => ({
                                    ...w,
                                    style: { ...w.style, show_timer: e.target.checked },
                                  }),
                                  true,
                                )
                              }
                            />
                            <span className="toggle-track">
                              <span className="toggle-thumb" />
                            </span>
                          </span>
                        </label>
                      </div>
                    </section>
                  )}

                  <div className="split-widgets">
                    <section className="card">
                      <div className="card-header">
                        <div>
                          <h2>Desktop widgets</h2>
                          <p>Active overlay modules</p>
                        </div>
                      </div>
                      <div className="widget-toggles">
                        {profile.widgets.map((widget) => (
                          <label key={widget.id} className="toggle-switch full">
                            <span>{WIDGET_LABELS[widget.kind]}</span>
                            <span className="toggle-switch-control">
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
                              <span className="toggle-track">
                                <span className="toggle-thumb" />
                              </span>
                            </span>
                          </label>
                        ))}
                      </div>
                      {clockWidget && (
                        <label className="slider-row">
                          <div className="slider-meta">
                            <span>Desktop clock size</span>
                            <span className="mono">
                              {(clockWidget.style.clock_font_size ?? 36).toFixed(0)} px
                            </span>
                          </div>
                          <input
                            type="range"
                            min={16}
                            max={96}
                            step={1}
                            value={clockWidget.style.clock_font_size ?? 36}
                            onChange={(e) =>
                              updateWidget('clock_info', (w) => ({
                                ...w,
                                style: {
                                  ...w.style,
                                  clock_font_size: parseFloat(e.target.value),
                                },
                              }))
                            }
                          />
                        </label>
                      )}
                      <hr className="card-divider" />
                      <label className="toggle-switch full">
                        <span>Run on Windows startup</span>
                        <span className="toggle-switch-control">
                          <input
                            type="checkbox"
                            checked={runOnStartup}
                            onChange={(e) => void handleToggleRunOnStartup(e.target.checked)}
                          />
                          <span className="toggle-track">
                            <span className="toggle-thumb" />
                          </span>
                        </span>
                      </label>
                      <div className="shortcut-note">
                        <span>Drag or resize overlay widgets</span>
                        <span className="kbd-combo">
                          <kbd>Ctrl</kbd>
                          <kbd>Shift</kbd>
                          <kbd>E</kbd>
                        </span>
                      </div>
                    </section>

                    {lyricsWidget && (
                      <section className="card">
                        <div className="card-header">
                          <div>
                            <h2>Kinetic lyrics</h2>
                            <p>Typography scale and timeline sync offset</p>
                          </div>
                          <button
                            type="button"
                            className="btn-subtle"
                            onClick={() => {
                              void invoke<number>('clear_lyrics_cache')
                                .then(() => {
                                  setErrorText(null);
                                })
                                .catch((err) => setErrorText(String(err)));
                            }}
                          >
                            <RotateCcwIcon />
                            <span>Clear cache</span>
                          </button>
                        </div>
                        <div className="lyrics-controls">
                          <label className="slider-row">
                            <div className="slider-meta">
                              <span>Base font size</span>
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
                              <span>Emphasis scale</span>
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
                            <span>Sync offset</span>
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
                            <span>Line-synced reveal</span>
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
                                Paced words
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
                                Instant line
                              </button>
                            </div>
                          </div>

                          <div className="offset-bar">
                            <span>Lyrics provider</span>
                            <div className="segmented" aria-label="Lyrics provider">
                              {(
                                [
                                  { value: 'auto', label: 'Auto' },
                                  { value: 'lrcmux', label: 'LrcMux' },
                                  { value: 'lrclib', label: 'LRCLIB' },
                                ] as { value: LyricsProviderMode; label: string }[]
                              ).map((opt) => (
                                <button
                                  key={opt.value}
                                  type="button"
                                  className={
                                    (profile.lyrics_provider ?? 'auto') === opt.value
                                      ? 'active'
                                      : ''
                                  }
                                  onClick={() =>
                                    updateProfile(
                                      (prev) => ({ ...prev, lyrics_provider: opt.value }),
                                      true,
                                    )
                                  }
                                >
                                  {opt.label}
                                </button>
                              ))}
                            </div>
                          </div>
                          <p className="muted-note">
                            {(profile.lyrics_provider ?? 'auto') === 'lrcmux'
                              ? 'Queries LrcMux only (word-level sync when available).'
                              : (profile.lyrics_provider ?? 'auto') === 'lrclib'
                                ? 'Queries LRCLIB only (line-synced and plain lyrics).'
                                : 'Tries LrcMux first for word-level sync, falling back to LRCLIB.'}
                          </p>
                        </div>
                      </section>
                    )}
                  </div>
                </div>
              )}

              {tab === 'shapes' && visWidget && (
                <div key="shapes" className="panel-stack">
                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>Visualizer geometry</h2>
                        <p>Choose a built-in SVG template or sculpt a custom Bezier / SVG path</p>
                      </div>
                    </div>
                    <div className="shape-mode-grid">
                      {BUILTIN_SHAPES.map((item) => {
                        const active = activeShapeTemplate === item.mode;
                        return (
                          <button
                            key={item.mode}
                            type="button"
                            className={active ? 'shape-pill active' : 'shape-pill'}
                            onClick={() =>
                              updateWidget(
                                'visualizer',
                                (w) => {
                                  if (item.mode === 'custom_svg') {
                                    const currentTemplate = detectActiveShapeTemplate(
                                      w.style.shape_mode,
                                      w.style.custom_shape,
                                    );
                                    const nextCustom =
                                      currentTemplate === 'custom_svg'
                                        ? w.style.custom_shape
                                        : { ...BUILTIN_SVG_TEMPLATES.custom_svg };
                                    return {
                                      ...w,
                                      style: {
                                        ...w.style,
                                        shape_mode: 'custom_svg' as ShapeMode,
                                        custom_shape: nextCustom,
                                      },
                                    };
                                  }
                                  const tpl = BUILTIN_SVG_TEMPLATES[item.mode];
                                  return {
                                    ...w,
                                    style: {
                                      ...w.style,
                                      shape_mode: 'custom_svg' as ShapeMode,
                                      bar_direction:
                                        item.mode === 'linear_wave'
                                          ? 'mirror'
                                          : item.mode === 'radial_circle'
                                            ? 'outward'
                                            : w.style.bar_direction,
                                      show_album_art:
                                        item.mode === 'linear_wave'
                                          ? false
                                          : w.style.show_album_art,
                                      custom_shape: {
                                        ...tpl,
                                        contour_thickness:
                                          w.style.custom_shape.contour_thickness ?? 1.0,
                                        rotation_deg: w.style.custom_shape.rotation_deg ?? 0,
                                        pulse_strength:
                                          w.style.custom_shape.pulse_strength ?? 1.0,
                                        max_contours: w.style.custom_shape.max_contours ?? 128,
                                      },
                                    },
                                  };
                                },
                                true,
                              )
                            }
                          >
                            <ShapeGlyph mode={item.mode} />
                            <div>
                              <strong>{item.label}</strong>
                              <span>{item.hint}</span>
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </section>

                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>Bezier &amp; SVG bench</h2>
                        <p>Drag spline handles or drop an .svg vector file onto the grid</p>
                      </div>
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

                    {visWidget.style.shape_mode === 'custom_svg' && svgReport && (
                      <div className={`svg-impact-banner ${svgReport.tier}`}>
                        <div className="svg-impact-meta">
                          <strong>
                            SVG GPU impact:{' '}
                            {svgReport.tier === 'heavy'
                              ? 'Heavy'
                              : svgReport.tier === 'moderate'
                                ? 'Moderate'
                                : 'Safe'}
                          </strong>
                          <span className="mono">
                            {svgReport.subpath_count} subpaths · {svgReport.segment_count} segments ·{' '}
                            {svgReport.estimated_instances} instances
                          </span>
                          {svgReport.warning && <p>{svgReport.warning}</p>}
                          {svgReport.error && <p>{svgReport.error}</p>}
                        </div>
                        {(svgReport.tier === 'heavy' || svgReport.tier === 'moderate') && (
                          <button
                            type="button"
                            className="btn-primary"
                            onClick={() =>
                              updateWidget(
                                'visualizer',
                                (w) => ({
                                  ...w,
                                  style: {
                                    ...w.style,
                                    bar_count: svgReport.suggested_bar_count,
                                    custom_shape: {
                                      ...w.style.custom_shape,
                                      max_contours: svgReport.suggested_max_contours,
                                    },
                                  },
                                }),
                                true,
                              )
                            }
                          >
                            Apply safe GPU budget
                          </button>
                        )}
                      </div>
                    )}
                  </section>

                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>Bar &amp; SVG parameters</h2>
                        <p>Bar density, contour thickness, rotation, and aspect fitting</p>
                      </div>
                    </div>

                    <div className="controls-grid">
                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Bar count</span>
                          <span className="mono">{visWidget.style.bar_count} bars</span>
                        </div>
                        <input
                          type="range"
                          min={16}
                          max={128}
                          step={4}
                          value={visWidget.style.bar_count}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: { ...w.style, bar_count: parseInt(e.target.value, 10) },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Bar width</span>
                          <span className="mono">{(visWidget.style.bar_width ?? 1.0).toFixed(2)}x</span>
                        </div>
                        <input
                          type="range"
                          min={0.3}
                          max={3.0}
                          step={0.05}
                          value={visWidget.style.bar_width ?? 1.0}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: { ...w.style, bar_width: parseFloat(e.target.value) },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Bar spacing</span>
                          <span className="mono">{(visWidget.style.bar_spacing ?? 1.0).toFixed(2)}x</span>
                        </div>
                        <input
                          type="range"
                          min={0.4}
                          max={2.5}
                          step={0.05}
                          value={visWidget.style.bar_spacing ?? 1.0}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: { ...w.style, bar_spacing: parseFloat(e.target.value) },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Contour thickness</span>
                          <span className="mono">
                            {(visWidget.style.custom_shape.contour_thickness ?? 1.0).toFixed(2)}x
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0.25}
                          max={4.0}
                          step={0.05}
                          value={visWidget.style.custom_shape.contour_thickness ?? 1.0}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: {
                                ...w.style,
                                custom_shape: {
                                  ...w.style.custom_shape,
                                  contour_thickness: parseFloat(e.target.value),
                                },
                              },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Shape rotation</span>
                          <span className="mono">
                            {Math.round(visWidget.style.custom_shape.rotation_deg ?? 0)} deg
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0}
                          max={360}
                          step={5}
                          value={visWidget.style.custom_shape.rotation_deg ?? 0}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: {
                                ...w.style,
                                custom_shape: {
                                  ...w.style.custom_shape,
                                  rotation_deg: parseFloat(e.target.value),
                                },
                              },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Bass pulse strength</span>
                          <span className="mono">
                            {(visWidget.style.custom_shape.pulse_strength ?? 1.0).toFixed(2)}x
                          </span>
                        </div>
                        <input
                          type="range"
                          min={0.0}
                          max={3.0}
                          step={0.05}
                          value={visWidget.style.custom_shape.pulse_strength ?? 1.0}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: {
                                ...w.style,
                                custom_shape: {
                                  ...w.style.custom_shape,
                                  pulse_strength: parseFloat(e.target.value),
                                },
                              },
                            }))
                          }
                        />
                      </label>

                      <label className="slider-row">
                        <div className="slider-meta">
                          <span>Contour segment budget</span>
                          <span className="mono">
                            {visWidget.style.custom_shape.max_contours ?? 128} segs
                          </span>
                        </div>
                        <input
                          type="range"
                          min={32}
                          max={256}
                          step={16}
                          value={visWidget.style.custom_shape.max_contours ?? 128}
                          onChange={(e) =>
                            updateWidget('visualizer', (w) => ({
                              ...w,
                              style: {
                                ...w.style,
                                custom_shape: {
                                  ...w.style.custom_shape,
                                  max_contours: parseInt(e.target.value, 10),
                                },
                              },
                            }))
                          }
                        />
                      </label>

                      <div className="flex-control-stack">
                        <div className="offset-bar stacked">
                          <span>Bar shape</span>
                          <div className="segmented segmented-grid">
                            {BAR_SHAPE_OPTIONS.map((opt) => (
                              <button
                                key={opt.value}
                                type="button"
                                className={
                                  (visWidget.style.bar_shape ?? 'capsule') === opt.value
                                    ? 'active'
                                    : ''
                                }
                                onClick={() =>
                                  updateWidget(
                                    'visualizer',
                                    (w) => ({
                                      ...w,
                                      style: { ...w.style, bar_shape: opt.value },
                                    }),
                                    true,
                                  )
                                }
                              >
                                {opt.label}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="offset-bar">
                          <span>Growth direction</span>
                          <div className="segmented">
                            {BAR_DIRECTION_OPTIONS.map((opt) => (
                              <button
                                key={opt.value}
                                type="button"
                                className={
                                  (visWidget.style.bar_direction ?? 'outward') === opt.value
                                    ? 'active'
                                    : ''
                                }
                                onClick={() =>
                                  updateWidget(
                                    'visualizer',
                                    (w) => ({
                                      ...w,
                                      style: { ...w.style, bar_direction: opt.value },
                                    }),
                                    true,
                                  )
                                }
                              >
                                {opt.label}
                              </button>
                            ))}
                          </div>
                        </div>
                      </div>
                    </div>

                    <div className="bar-footer-row">
                      <label className="toggle-switch">
                        <span>Preserve SVG colors</span>
                        <span className="toggle-switch-control">
                          <input
                            type="checkbox"
                            checked={visWidget.style.custom_shape.preserve_svg_colors ?? true}
                            onChange={(e) =>
                              updateWidget(
                                'visualizer',
                                (w) => ({
                                  ...w,
                                  style: {
                                    ...w.style,
                                    custom_shape: {
                                      ...w.style.custom_shape,
                                      preserve_svg_colors: e.target.checked,
                                    },
                                  },
                                }),
                                true,
                              )
                            }
                          />
                          <span className="toggle-track">
                            <span className="toggle-thumb" />
                          </span>
                        </span>
                      </label>

                      <div className="offset-bar">
                        <span>Aspect mode</span>
                        <div className="segmented">
                          {(['fit', 'stretch'] as ShapeAspectMode[]).map((mode) => (
                            <button
                              key={mode}
                              type="button"
                              className={
                                (visWidget.style.custom_shape.aspect_mode ?? 'fit') === mode
                                  ? 'active'
                                  : ''
                              }
                              onClick={() =>
                                updateWidget(
                                  'visualizer',
                                  (w) => ({
                                    ...w,
                                    style: {
                                      ...w.style,
                                      custom_shape: {
                                        ...w.style.custom_shape,
                                        aspect_mode: mode,
                                      },
                                    },
                                  }),
                                  true,
                                )
                              }
                            >
                              {mode === 'fit' ? 'Fit' : 'Stretch'}
                            </button>
                          ))}
                        </div>
                      </div>
                    </div>
                  </section>
                </div>
              )}

              {tab === 'scripts' && (
                <div key="scripts" className="panel-stack">
                  <StyleScriptEditor
                    lyricsScript={lyricsWidget?.style.lyrics_style_script ?? ''}
                    clockScript={clockWidget?.style.clock_style_script ?? ''}
                    barScript={visWidget?.style.bar_style_script ?? ''}
                    onChangeLyricsScript={(next) =>
                      updateWidget('kinetic_lyrics', (w) => ({
                        ...w,
                        style: { ...w.style, lyrics_style_script: next },
                      }))
                    }
                    onChangeClockScript={(next) =>
                      updateWidget('clock_info', (w) => ({
                        ...w,
                        style: { ...w.style, clock_style_script: next },
                      }))
                    }
                    onChangeBarScript={(next) =>
                      updateWidget('visualizer', (w) => ({
                        ...w,
                        style: { ...w.style, bar_style_script: next },
                      }))
                    }
                  />
                </div>
              )}

              {tab === 'sources' && (
                <div key="sources" className="panel-stack">
                  <section className="card">
                    <div className="card-header">
                      <div>
                        <h2>WASAPI capture mode</h2>
                        <p>Follow the active SMTC player or capture all system render audio</p>
                      </div>
                      <button type="button" className="btn-subtle" onClick={() => void handleRefreshSources()}>
                        <RefreshIcon />
                        <span>Refresh</span>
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
                        <strong>Auto active player</strong>
                        <span>Tracks whichever SMTC media session is currently playing</span>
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
                        <strong>System render loopback</strong>
                        <span>Captures combined desktop audio output across every app</span>
                      </button>
                    </div>
                  </section>

                  <section className="card split-two">
                    <div>
                      <div className="card-header">
                        <div>
                          <h2>Active media sessions</h2>
                          <p>Detected via Windows SMTC</p>
                        </div>
                      </div>
                      {audioSources.smtc_sessions.length === 0 ? (
                        <p className="muted-note">No active SMTC media session detected</p>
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
                                <span className={sess.is_playing ? 'state-tag playing' : 'state-tag'}>
                                  <span className={sess.is_playing ? 'sync-dot' : 'sync-dot warn'} />
                                  <span>{sess.is_playing ? 'Playing' : 'Paused'}</span>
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
                          <h2>Lock to process</h2>
                          <p>Bind WASAPI process tree loopback to an executable</p>
                        </div>
                      </div>

                      <div className="custom-proc-form">
                        <input
                          type="text"
                          placeholder="Filter or enter process name"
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
                          <LockIcon />
                          <span>Lock</span>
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
              </fieldset>
            </>
          )}
        </main>
      </div>

      {showOnboarding && profile && (
        <OnboardingWizard
          profile={profile}
          monitors={monitors}
          presets={userPresets}
          runOnStartup={runOnStartup}
          onRefreshMonitors={() => {
            void invoke<DisplayMonitorItem[]>('list_monitors')
              .then(setMonitors)
              .catch((err) => setErrorText(String(err)));
          }}
          onSelectMonitor={(monitorId) =>
            updateProfile((prev) => ({ ...prev, target_monitor: monitorId }), true)
          }
          onChangeFps={(fps) =>
            updateProfile((prev) => ({ ...prev, max_fps: fps }), true)
          }
          onChangeRenderScale={(scale) =>
            updateProfile((prev) => ({ ...prev, render_scale: scale }), true)
          }
          onApplyPreset={handleLoadUserPreset}
          onToggleRunOnStartup={handleToggleRunOnStartup}
          onComplete={handleCompleteOnboarding}
        />
      )}

      {showMonitorModal && !showOnboarding && profile && (
        <div className="modal-backdrop" role="dialog" aria-modal="true">
          <div className="modal-card">
            <div className="card-header">
              <div>
                <h2>Choose desktop monitor</h2>
                <p>
                  Multiple displays detected. Select which display renders the Musicrobo overlay.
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
                Use selected monitor &amp; close
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
