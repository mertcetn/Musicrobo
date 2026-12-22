import React, { useState } from 'react';
import { DisplayMonitorItem, UserPresetMeta, WidgetProfile } from '../types';
import { MonitorPicker } from './MonitorPicker';
import { CheckIcon, MusicroboLogo, PresetSpecimen, RefreshIcon } from './Icons';

interface OnboardingWizardProps {
  profile: WidgetProfile;
  monitors: DisplayMonitorItem[];
  presets: UserPresetMeta[];
  runOnStartup: boolean;
  onRefreshMonitors: () => void;
  onSelectMonitor: (monitorId: string) => void;
  onChangeFps: (fps: number) => void;
  onChangeRenderScale: (scale: number) => void;
  onApplyPreset: (name: string) => Promise<void>;
  onToggleRunOnStartup: (enabled: boolean) => Promise<void>;
  onComplete: (overrides?: {
    target_monitor?: string | null;
    max_fps?: number;
    render_scale?: number;
  }) => Promise<void>;
}

const STEPS = ['Welcome', 'Monitor', 'Performance', 'Preset', 'Startup'] as const;

export const OnboardingWizard: React.FC<OnboardingWizardProps> = ({
  profile,
  monitors,
  presets,
  runOnStartup,
  onRefreshMonitors,
  onSelectMonitor,
  onChangeFps,
  onChangeRenderScale,
  onApplyPreset,
  onToggleRunOnStartup,
  onComplete,
}) => {
  const [step, setStep] = useState(0);
  const [busy, setBusy] = useState(false);

  const primaryMonitor = monitors.find((m) => m.is_primary) ?? monitors[0] ?? null;
  const activeMonitor =
    monitors.find((m) => m.id === profile.target_monitor) ?? primaryMonitor;
  const fps = profile.max_fps ?? 30;
  const renderScale = profile.render_scale ?? 1.0;

  const ensureDefaultMonitor = () => {
    if (!profile.target_monitor && primaryMonitor) {
      onSelectMonitor(primaryMonitor.id);
    }
  };

  const handleSkipWelcome = async () => {
    setBusy(true);
    try {
      await onComplete({
        target_monitor: profile.target_monitor ?? primaryMonitor?.id ?? null,
        max_fps: 30,
        render_scale: 1.0,
      });
    } finally {
      setBusy(false);
    }
  };

  const handleSkipMonitor = () => {
    if (primaryMonitor) {
      onSelectMonitor(primaryMonitor.id);
    }
    setStep(2);
  };

  const handleNextMonitor = () => {
    ensureDefaultMonitor();
    setStep(2);
  };

  const handleSkipPerformance = () => {
    onChangeFps(30);
    onChangeRenderScale(1.0);
    setStep(3);
  };

  const handleSkipPreset = async () => {
    setBusy(true);
    try {
      if (profile.profile_name !== 'Cosmic Clarity') {
        await onApplyPreset('Cosmic Clarity');
      }
      setStep(4);
    } finally {
      setBusy(false);
    }
  };

  const handleSkipStartup = async () => {
    setBusy(true);
    try {
      if (runOnStartup) {
        await onToggleRunOnStartup(false);
      }
      await onComplete();
    } finally {
      setBusy(false);
    }
  };

  const handleFinish = async () => {
    setBusy(true);
    try {
      await onComplete();
    } finally {
      setBusy(false);
    }
  };

  const monitorLabel = activeMonitor
    ? `${activeMonitor.width}x${activeMonitor.height}${activeMonitor.is_primary ? ' (Primary)' : ''}`
    : 'Primary display';

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
      <div className="modal-card wizard-card">
        <div className="wizard-top">
          <div className="wizard-progress" aria-label="Setup steps">
            {STEPS.map((label, idx) => {
              const statusClass =
                idx === step ? 'active' : idx < step ? 'done' : '';
              return (
                <div
                  key={label}
                  className={statusClass ? `wizard-step-pill ${statusClass}` : 'wizard-step-pill'}
                >
                  <span className="wizard-step-dot">
                    {idx < step ? <CheckIcon /> : idx + 1}
                  </span>
                  <span>{label}</span>
                </div>
              );
            })}
          </div>

          <div className="wizard-live-pill">
            <span className="wizard-live-dot" aria-hidden="true" />
            <span>Live preview active on desktop</span>
          </div>
        </div>

        <div className="wizard-body">
          {step === 0 && (
            <div className="wizard-welcome-hero">
              <div className="wizard-logo-wrap">
                <MusicroboLogo className="wizard-logo" />
              </div>
              <h2 id="wizard-title">Welcome to Musicrobo Studio</h2>
              <p>
                Your desktop visualizer is already running live behind your icons. Every choice in
                this quick setup updates your desktop instantly so you can preview it before moving
                on.
              </p>
              <div className="wizard-highlights">
                <div className="wizard-highlight-item">
                  <strong>Behind-icons overlay</strong>
                  <span>Sits cleanly above static or live wallpapers without stealing focus.</span>
                </div>
                <div className="wizard-highlight-item">
                  <strong>Instant live preview</strong>
                  <span>Monitor, FPS, resolution, and presets apply immediately as you pick them.</span>
                </div>
                <div className="wizard-highlight-item">
                  <strong>Edit anytime</strong>
                  <span>
                    Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>E</kbd> on the desktop to drag or
                    resize widgets.
                  </span>
                </div>
              </div>
            </div>
          )}

          {step === 1 && (
            <div className="wizard-step-content">
              <div className="card-header">
                <div>
                  <h2 id="wizard-title">Select monitor</h2>
                  <p>
                    Click any display to move the live visualizer there immediately.
                  </p>
                </div>
                <button type="button" className="btn-subtle" onClick={onRefreshMonitors}>
                  <RefreshIcon />
                  <span>Detect</span>
                </button>
              </div>
              <MonitorPicker
                monitors={monitors}
                selectedId={profile.target_monitor}
                onSelect={onSelectMonitor}
              />
            </div>
          )}

          {step === 2 && (
            <div className="wizard-step-content">
              <div className="card-header">
                <div>
                  <h2 id="wizard-title">FPS &amp; Resolution</h2>
                  <p>
                    Tune smoothness and GPU usage. Changes apply to your desktop overlay live.
                  </p>
                </div>
              </div>

              <div className="perf-stack">
                <label className="slider-row">
                  <div className="slider-meta">
                    <span>Frame rate cap</span>
                    <span className="mono">{fps} FPS</span>
                  </div>
                  <input
                    type="range"
                    min={5}
                    max={60}
                    step={5}
                    value={fps}
                    onChange={(e) => onChangeFps(parseInt(e.target.value, 10))}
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
                        className={Math.abs(renderScale - opt.scale) < 0.05 ? 'active' : ''}
                        onClick={() => onChangeRenderScale(opt.scale)}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            </div>
          )}

          {step === 3 && (
            <div className="wizard-step-content">
              <div className="card-header">
                <div>
                  <h2 id="wizard-title">Choose a preset</h2>
                  <p>
                    Click a preset to preview it live on your desktop, or skip and create your own
                    layout in Studio.
                  </p>
                </div>
              </div>

              {presets.length === 0 ? (
                <p className="muted-note">No presets available yet. You can continue with the default layout.</p>
              ) : (
                <div className="wizard-preset-grid">
                  {presets.map((up) => {
                    const active = profile.profile_name === up.name;
                    return (
                      <button
                        key={up.file_stem}
                        type="button"
                        disabled={busy}
                        className={active ? 'wizard-preset-card active' : 'wizard-preset-card'}
                        onClick={() => {
                          setBusy(true);
                          void onApplyPreset(up.name).finally(() => setBusy(false));
                        }}
                      >
                        <PresetSpecimen name={up.name} />
                        <div className="wizard-preset-meta">
                          <strong>{up.name}</strong>
                          <span>{active ? 'Active on desktop' : 'Click to preview'}</span>
                        </div>
                        {active && <span className="active-dot" aria-label="Active" />}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {step === 4 && (
            <div className="wizard-step-content">
              <div className="card-header">
                <div>
                  <h2 id="wizard-title">Startup &amp; finish</h2>
                  <p>Choose whether Musicrobo should launch automatically with Windows.</p>
                </div>
              </div>

              <label className="toggle-switch full wizard-startup-card">
                <div>
                  <strong>Run on startup</strong>
                  <p>Launch Musicrobo automatically when Windows starts</p>
                </div>
                <span className="toggle-switch-control">
                  <input
                    type="checkbox"
                    checked={runOnStartup}
                    disabled={busy}
                    onChange={(e) => {
                      const next = e.target.checked;
                      setBusy(true);
                      void onToggleRunOnStartup(next).finally(() => setBusy(false));
                    }}
                  />
                  <span className="toggle-track">
                    <span className="toggle-thumb" />
                  </span>
                </span>
              </label>

              <div className="wizard-summary">
                <div className="wizard-summary-row">
                  <span>Monitor</span>
                  <strong>{monitorLabel}</strong>
                </div>
                <div className="wizard-summary-row">
                  <span>FPS</span>
                  <strong className="mono">{fps} FPS</strong>
                </div>
                <div className="wizard-summary-row">
                  <span>Resolution</span>
                  <strong className="mono">{Math.round(renderScale * 100)}%</strong>
                </div>
                <div className="wizard-summary-row">
                  <span>Preset</span>
                  <strong>{profile.profile_name}</strong>
                </div>
                <div className="wizard-summary-row">
                  <span>Run on startup</span>
                  <strong>{runOnStartup ? 'Enabled' : 'Disabled'}</strong>
                </div>
              </div>
            </div>
          )}
        </div>

        <div className="wizard-footer">
          <div className="wizard-footer-left">
            {step > 0 && (
              <button
                type="button"
                className="btn-subtle"
                disabled={busy}
                onClick={() => setStep((s) => Math.max(0, s - 1))}
              >
                Back
              </button>
            )}
          </div>

          <div className="wizard-footer-right">
            {step === 0 && (
              <>
                <button
                  type="button"
                  className="btn-subtle"
                  disabled={busy}
                  onClick={() => void handleSkipWelcome()}
                >
                  Skip
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={busy}
                  onClick={() => setStep(1)}
                >
                  Next
                </button>
              </>
            )}

            {step === 1 && (
              <>
                <button
                  type="button"
                  className="btn-subtle"
                  disabled={busy}
                  onClick={handleSkipMonitor}
                >
                  Skip
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={busy}
                  onClick={handleNextMonitor}
                >
                  Next
                </button>
              </>
            )}

            {step === 2 && (
              <>
                <button
                  type="button"
                  className="btn-subtle"
                  disabled={busy}
                  onClick={handleSkipPerformance}
                >
                  Skip
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={busy}
                  onClick={() => setStep(3)}
                >
                  Next
                </button>
              </>
            )}

            {step === 3 && (
              <>
                <button
                  type="button"
                  className="btn-subtle"
                  disabled={busy}
                  onClick={() => void handleSkipPreset()}
                >
                  Skip &amp; create your own
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={busy}
                  onClick={() => setStep(4)}
                >
                  Next
                </button>
              </>
            )}

            {step === 4 && (
              <>
                <button
                  type="button"
                  className="btn-subtle"
                  disabled={busy}
                  onClick={() => void handleSkipStartup()}
                >
                  Skip
                </button>
                <button
                  type="button"
                  className="btn-primary"
                  disabled={busy}
                  onClick={() => void handleFinish()}
                >
                  Finish
                </button>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
