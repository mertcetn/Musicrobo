import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  BAR_SCRIPT_EXAMPLES,
  CLOCK_SCRIPT_EXAMPLES,
  LYRICS_SCRIPT_EXAMPLES,
  StyleDiagnostic,
} from '../types';
import { BookOpenIcon, RotateCcwIcon } from './Icons';

interface StyleScriptEditorProps {
  lyricsScript: string;
  clockScript: string;
  barScript: string;
  onChangeLyricsScript: (next: string) => void;
  onChangeClockScript: (next: string) => void;
  onChangeBarScript: (next: string) => void;
}

type ScriptTarget = 'lyrics' | 'clock' | 'bars';

export const StyleScriptEditor: React.FC<StyleScriptEditorProps> = ({
  lyricsScript,
  clockScript,
  barScript,
  onChangeLyricsScript,
  onChangeClockScript,
  onChangeBarScript,
}) => {
  const [target, setTarget] = useState<ScriptTarget>('lyrics');
  const [diagnostics, setDiagnostics] = useState<StyleDiagnostic[]>([]);
  const [showDocs, setShowDocs] = useState(false);

  const activeScript =
    target === 'lyrics' ? lyricsScript : target === 'clock' ? clockScript : barScript;
  const setActiveScript =
    target === 'lyrics'
      ? onChangeLyricsScript
      : target === 'clock'
        ? onChangeClockScript
        : onChangeBarScript;
  const examples =
    target === 'lyrics'
      ? LYRICS_SCRIPT_EXAMPLES
      : target === 'clock'
        ? CLOCK_SCRIPT_EXAMPLES
        : BAR_SCRIPT_EXAMPLES;

  useEffect(() => {
    let cancelled = false;
    const handle = window.setTimeout(() => {
      if (!activeScript.trim()) {
        setDiagnostics([]);
        return;
      }
      void invoke<StyleDiagnostic[]>('validate_style_script_cmd', { script: activeScript })
        .then((res) => {
          if (!cancelled) {
            setDiagnostics(res);
          }
        })
        .catch(() => {
          if (!cancelled) {
            setDiagnostics([]);
          }
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [activeScript]);

  const errorCount = diagnostics.filter((d) => d.severity === 'error').length;
  const warnCount = diagnostics.filter((d) => d.severity === 'warning').length;

  const statusTone =
    activeScript.trim() === ''
      ? 'ok'
      : errorCount > 0
        ? 'err'
        : warnCount > 0
          ? 'warn'
          : 'ok';

  const statusLabel =
    activeScript.trim() === ''
      ? 'Built-in theme'
      : errorCount > 0
        ? `${errorCount} ${errorCount === 1 ? 'error' : 'errors'}`
        : warnCount > 0
          ? `${warnCount} ${warnCount === 1 ? 'warning' : 'warnings'}`
          : 'Syntax valid';

  return (
    <div className="panel-stack">
      <section className="card">
        <div className="card-header">
          <div>
            <h2>Style script engine</h2>
            <p>
              Rule expressions evaluated per word, character, or spectrum bar
            </p>
          </div>
          <div className="segmented" role="tablist" aria-label="Script target">
            <button
              type="button"
              className={target === 'lyrics' ? 'active' : ''}
              onClick={() => setTarget('lyrics')}
            >
              Lyrics
            </button>
            <button
              type="button"
              className={target === 'clock' ? 'active' : ''}
              onClick={() => setTarget('clock')}
            >
              Clock
            </button>
            <button
              type="button"
              className={target === 'bars' ? 'active' : ''}
              onClick={() => setTarget('bars')}
            >
              Visualizer bars
            </button>
          </div>
        </div>

        <div className="script-toolbar">
          <div className="script-presets">
            {examples.map((ex) => (
              <button
                key={ex.name}
                type="button"
                className="btn-subtle"
                onClick={() => setActiveScript(ex.script)}
              >
                {ex.name}
              </button>
            ))}
            <button
              type="button"
              className="btn-subtle"
              onClick={() => setActiveScript('')}
            >
              <RotateCcwIcon />
              <span>Clear</span>
            </button>
          </div>

          <div className="script-status">
            <span className={`diag-status ${statusTone}`}>
              <span className="diag-dot" />
              <span>{statusLabel}</span>
            </span>
            <button
              type="button"
              className="btn-subtle"
              onClick={() => setShowDocs((v) => !v)}
            >
              <BookOpenIcon />
              <span>{showDocs ? 'Hide reference' : 'Reference'}</span>
            </button>
          </div>
        </div>

        <label className="field-group">
          <textarea
            className="script-editor-box code-input"
            rows={11}
            spellCheck={false}
            placeholder={
              target === 'lyrics'
                ? 'transparency = 1\nborder = 2\nborder-color = #e5a03b'
                : target === 'clock'
                  ? 'color = rainbow(char_t + time * 0.2)\nborder = 1.2\nborder-color = black'
                  : 'color = album_primary\ntip-color = #ffffff if freq > 0.5; album_secondary else'
            }
            value={activeScript}
            onChange={(e) => setActiveScript(e.target.value)}
          />
        </label>

        {diagnostics.length > 0 && (
          <div className="diag-list" role="status">
            {diagnostics.map((d, i) => (
              <div key={`${d.line}-${i}`} className={`diag-item ${d.severity}`}>
                <span className="mono">Line {d.line}</span>
                <span>{d.message}</span>
              </div>
            ))}
          </div>
        )}

        {showDocs && (
          <div className="script-cheat-sheet">
            <div className="guide-section">
              <strong>1. Rule syntax &amp; operators</strong>
              <p className="mono">
                property = expr if condition; expr if condition; fallback else
                {' '}(also supports <code>property: value</code>)
              </p>
              <p>
                Arithmetic: <code>+</code> <code>-</code> <code>*</code> <code>/</code>{' '}
                <code>%</code> (Euclidean modulo). Comparisons: <code>==</code> <code>!=</code>{' '}
                <code>&lt;</code> <code>&lt;=</code> <code>&gt;</code> <code>&gt;=</code>. Logic:{' '}
                <code>and</code>/<code>&amp;&amp;</code>, <code>or</code>/<code>||</code>,{' '}
                <code>not</code>/<code>!</code>. Comments start with <code>//</code> or{' '}
                <code># </code>. Full specification in{' '}
                <code>docs/wiki/Style-Script-Reference.md</code>
              </p>
            </div>

            <div className="guide-section">
              <strong>2. Color formats</strong>
              <p>
                <code>#rgb</code>, <code>#rrggbb</code>, <code>#rrggbbaa</code> &bull;{' '}
                <code>rgb(r,g,b)</code> / <code>rgba(r,g,b,a)</code> (auto-scales{' '}
                <code>0..255</code> or <code>0..1</code>) &bull; <code>hsl(h, s, l)</code> /{' '}
                <code>hsla(h, s, l, a)</code> (hue <code>0..360</code> deg; s/l{' '}
                <code>0..100</code> or <code>0..1</code>) &bull;{' '}
                <code>rainbow(t[, s, l])</code> (<code>0..1</code> spectrum) &bull;{' '}
                <code>palette(t, c1, c2, ...)</code> &bull; Named colors:{' '}
                <code>white</code>, <code>black</code>, <code>red</code>, <code>blue</code>,{' '}
                <code>cyan</code>, <code>magenta</code>, <code>yellow</code>, <code>orange</code>,{' '}
                <code>purple</code>, <code>pink</code>, <code>gold</code>, <code>transparent</code>{' '}
                &bull; <code>album_primary</code>, <code>album_secondary</code>,{' '}
                <code>wallpaper-primary</code> &bull; <code>reverse(color)</code>
              </p>
            </div>

            <div className="guide-section">
              <strong>3. Math &amp; helper functions</strong>
              <p>
                <code>randint(min, max)</code>, <code>randfloat(min, max)</code>,{' '}
                <code>clamp(x, min, max)</code>, <code>lerp(a, b, t)</code>,{' '}
                <code>reverse(color)</code>, <code>min(a, b)</code>, <code>max(a, b)</code>,{' '}
                <code>sin(rad)</code>, <code>cos(rad)</code>, <code>abs(x)</code>
              </p>
            </div>

            <div className="guide-section">
              <strong>4. Variables</strong>
              <div className="guide-grid">
                <div>
                  <span className="guide-subtitle">Lyrics &amp; Clock</span>
                  <ul>
                    <li><code>connector</code>, <code>emphasis</code>, <code>normal</code>: bool tier</li>
                    <li><code>active</code>, <code>past</code>, <code>upcoming</code>: bool timing</li>
                    <li><code>first</code>, <code>last</code>: bool word position in phrase</li>
                    <li><code>word_idx</code> / <code>word_count</code> / <code>word_t</code> (<code>0..1</code>)</li>
                    <li><code>char_idx</code> / <code>char_count</code> / <code>char_t</code> (<code>0..1</code>, enables per-char mode)</li>
                    <li><code>line_idx</code>: integer line index</li>
                  </ul>
                </div>
                <div>
                  <span className="guide-subtitle">Visualizer bars &amp; audio</span>
                  <ul>
                    <li><code>bar_idx</code> (<code>0..bar_count-1</code>), <code>bar_count</code> (<code>16..128</code>)</li>
                    <li><code>bar_t</code> (<code>0.0..1.0</code> around shape/wave)</li>
                    <li><code>freq</code> (bar energy <code>0..~1</code>), <code>rms</code> (loudness)</li>
                    <li><code>bass</code>, <code>mid</code>, <code>high</code>, <code>beat</code> (<code>0..1.5</code>)</li>
                    <li><code>time</code> (seconds), <code>album_primary</code>, <code>album_secondary</code>, <code>wallpaper-primary</code></li>
                  </ul>
                </div>
              </div>
            </div>

            <div className="guide-section">
              <strong>5. Properties</strong>
              <div className="guide-grid">
                <div>
                  <span className="guide-subtitle">Lyrics &amp; Clock properties</span>
                  <ul>
                    <li><code>type</code>: <code>solid</code> | <code>neon</code> | <code>gradient</code> (def <code>solid</code>)</li>
                    <li><code>color</code>: color (def tier white or accent)</li>
                    <li><code>transparency</code>: <code>0.0</code> opaque to <code>1.0</code> invisible (def <code>0.0</code>)</li>
                    <li><code>opacity</code>: <code>0.0</code> to <code>1.0</code> (alternative to transparency)</li>
                    <li><code>border</code>: contour stroke px <code>0..12</code> (def <code>0</code>)</li>
                    <li><code>border-color</code>: color (def text color when border &gt; 0)</li>
                    <li><code>background-color</code>: per-character backdrop color</li>
                    <li><code>background-transparency</code>: <code>0.0</code> opaque to <code>1.0</code> invisible (def <code>1.0</code>)</li>
                    <li><code>padding</code> / <code>border-radius</code>: px <code>0..24</code> / <code>0..32</code> (def <code>2</code> / <code>4</code>)</li>
                    <li><code>glow</code> / <code>glow-color</code>: <code>0..2.0</code> (def <code>0</code>, <code>1</code> in neon) / color</li>
                    <li><code>shadow</code> / <code>shadow-blur</code> / <code>shadow-color</code> / <code>shadow-offset-x</code> / <code>shadow-offset-y</code>: <code>0..2.0</code> / px <code>0..32</code> (def <code>4</code>) / color / px <code>-64..64</code> (def <code>3</code> / <code>4</code>); <code>blur</code>: <code>0..4.0</code> (def <code>0</code>)</li>
                    <li><code>size</code>: multiplier <code>0.1..12.0</code></li>
                    <li><code>font-family</code>, <code>weight</code> (<code>100..900</code>), <code>italic</code> (bool), <code>letter-spacing</code> (em <code>-0.5..2</code>)</li>
                    <li><code>text-case</code>: <code>upper</code> | <code>lower</code> | <code>capitalize</code> | <code>none</code>; <code>text-decoration</code>: <code>underline</code> | <code>overline</code> | <code>strike</code></li>
                    <li><code>direction</code>: <code>auto</code> | <code>ltr</code> | <code>rtl</code>; <code>start</code>: <code>top|middle|bottom, left|middle|right</code>; <code>anim</code>: <code>spring</code> | <code>fade</code> | <code>slide-up</code> | <code>typewriter</code> | <code>bounce</code></li>
                    <li><code>rotation</code> (deg), <code>skew</code> (<code>-1.5..1.5</code>), <code>mirrored</code> (<code>x</code> | <code>y</code> | <code>xy</code>), <code>scale-x</code> / <code>scale-y</code> (<code>0.2..4.0</code>), <code>offset-x</code> / <code>offset-y</code> (px)</li>
                  </ul>
                </div>
                <div>
                  <span className="guide-subtitle">Visualizer bar properties</span>
                  <ul>
                    <li><code>color</code>: base bar color (def <code>album_primary</code>)</li>
                    <li><code>tip-color</code>: bar tip gradient color (def matches <code>color</code> when set, else <code>album_secondary</code>)</li>
                    <li><code>height</code> / <code>scale</code>: height multiplier <code>0.05..4.0</code> (def <code>1.0</code>)</li>
                    <li><code>width</code>: overrides Studio <code>Bar Width</code> (<code>0.2..4.0</code>)</li>
                    <li><code>transparency</code> / <code>opacity</code>: <code>0.0..1.0</code> (def <code>0</code> / <code>1</code>)</li>
                    <li><code>glow</code> / <code>glow-color</code>: outer glow intensity <code>0.0..3.0</code> (def <code>0</code> in script, <code>1</code> when <code>glow-color</code> set) / RGB color</li>
                    <li><code>shape</code>: <code>capsule</code> | <code>sharp</code> | <code>dots</code> | <code>needle</code> | <code>ribbon</code> | <code>curve</code></li>
                    <li><code>direction</code>: <code>outward</code> | <code>inward</code> | <code>mirror</code></li>
                  </ul>
                </div>
              </div>
            </div>
          </div>
        )}
      </section>
    </div>
  );
};
