import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  BAR_SCRIPT_EXAMPLES,
  LYRICS_SCRIPT_EXAMPLES,
  StyleDiagnostic,
} from '../types';

interface StyleScriptEditorProps {
  lyricsScript: string;
  barScript: string;
  onChangeLyricsScript: (next: string) => void;
  onChangeBarScript: (next: string) => void;
}

type ScriptTarget = 'lyrics' | 'bars';

export const StyleScriptEditor: React.FC<StyleScriptEditorProps> = ({
  lyricsScript,
  barScript,
  onChangeLyricsScript,
  onChangeBarScript,
}) => {
  const [target, setTarget] = useState<ScriptTarget>('lyrics');
  const [diagnostics, setDiagnostics] = useState<StyleDiagnostic[]>([]);
  const [showDocs, setShowDocs] = useState(false);

  const activeScript = target === 'lyrics' ? lyricsScript : barScript;
  const setActiveScript = target === 'lyrics' ? onChangeLyricsScript : onChangeBarScript;
  const examples = target === 'lyrics' ? LYRICS_SCRIPT_EXAMPLES : BAR_SCRIPT_EXAMPLES;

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

  return (
    <div className="panel-stack">
      <section className="card">
        <div className="card-header">
          <div>
            <h2>Style Script Engine (CSS-like Rule Syntax)</h2>
            <p>
              Customize Kinetic Lyrics or Visualizer Bars per word/bar with conditional expressions
              and deterministic random helpers.
            </p>
          </div>
          <div className="segmented" role="tablist" aria-label="Script Target">
            <button
              type="button"
              className={target === 'lyrics' ? 'active' : ''}
              onClick={() => setTarget('lyrics')}
            >
              Lyrics Script
            </button>
            <button
              type="button"
              className={target === 'bars' ? 'active' : ''}
              onClick={() => setTarget('bars')}
            >
              Visualizer Bars Script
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
              Clear Script
            </button>
          </div>

          <div className="script-status">
            {activeScript.trim() === '' ? (
              <span className="diag-badge ok">Using built-in theme</span>
            ) : errorCount > 0 ? (
              <span className="diag-badge err">{errorCount} error(s)</span>
            ) : warnCount > 0 ? (
              <span className="diag-badge warn">{warnCount} warning(s)</span>
            ) : (
              <span className="diag-badge ok">Syntax valid</span>
            )}
            <button
              type="button"
              className="btn-subtle"
              onClick={() => setShowDocs((v) => !v)}
            >
              {showDocs ? 'Hide Syntax Guide' : 'Syntax Guide'}
            </button>
          </div>
        </div>

        <label className="field-group">
          <textarea
            className="script-editor-box"
            rows={11}
            spellCheck={false}
            placeholder={
              target === 'lyrics'
                ? 'transparency = 1\nborder = 2\nborder-color = #38d6f5\nsize = randfloat(0.6, 0.85) if connector; randfloat(1.2, 1.5) if emphasis; 1.0 else'
                : 'color = album_primary\ntip-color = #ffffff if freq > 0.5; album_secondary else\nshape = needle if beat > 0.35; capsule else'
            }
            value={activeScript}
            onChange={(e) => setActiveScript(e.target.value)}
          />
        </label>

        {diagnostics.length > 0 && (
          <div className="diag-list" role="status">
            {diagnostics.map((d, i) => (
              <div key={`${d.line}-${i}`} className={`diag-item ${d.severity}`}>
                <span className="mono">Line {d.line}:</span>
                <span>{d.message}</span>
              </div>
            ))}
          </div>
        )}

        {showDocs && (
          <div className="script-cheat-sheet">
            <div className="guide-section">
              <strong>1. Rule Syntax &amp; Operators</strong>
              <p className="mono">
                property = expr if condition; expr if condition; fallback else
              </p>
              <p>
                Arithmetic: <code>+</code> <code>-</code> <code>*</code> <code>/</code>{' '}
                <code>%</code> (Euclidean modulo). Comparisons: <code>==</code> <code>!=</code>{' '}
                <code>&lt;</code> <code>&lt;=</code> <code>&gt;</code> <code>&gt;=</code>. Logic:{' '}
                <code>and</code>/<code>&amp;&amp;</code>, <code>or</code>/<code>||</code>,{' '}
                <code>not</code>/<code>!</code>. Comments start with <code>//</code> or{' '}
                <code># </code> (with a space). Full reference in{' '}
                <code>docs/wiki/Style-Script-Reference.md</code> (GitHub Wiki).
              </p>
            </div>

            <div className="guide-section">
              <strong>2. Color Formats (accepted by every color property)</strong>
              <p>
                <code>#rgb</code> / <code>#rrggbb</code> / <code>#rrggbbaa</code> &bull;{' '}
                <code>rgb(r,g,b)</code> / <code>rgba(r,g,b,a)</code> (auto-scales{' '}
                <code>0..255</code> or <code>0..1</code>; alpha <code>0..255</code> or{' '}
                <code>0..1</code>) &bull; <code>hsl(h, s, l)</code> /{' '}
                <code>hsla(h, s, l, a)</code> (hue <code>0..360</code> deg wrapping; s/l{' '}
                <code>0..100</code> or <code>0..1</code>) &bull;{' '}
                <code>rainbow(t[, s, l])</code> (wrapping <code>0..1</code> spectrum) &bull;{' '}
                <code>palette(t, c1, c2, ...)</code> (smooth loop across stops) &bull; Named CSS
                colors: <code>white</code>, <code>black</code>, <code>red</code>,{' '}
                <code>blue</code>, <code>cyan</code>, <code>magenta</code>, <code>yellow</code>,{' '}
                <code>orange</code>, <code>purple</code>, <code>pink</code>, <code>gold</code>,{' '}
                <code>transparent</code>, etc. &bull; <code>album_primary</code>,{' '}
                <code>album_secondary</code>.
              </p>
            </div>

            <div className="guide-section">
              <strong>3. Built-in Math &amp; Helper Functions</strong>
              <p>
                <code>randint(min, max)</code> (deterministic int),{' '}
                <code>randfloat(min, max)</code> (deterministic float),{' '}
                <code>clamp(x, min, max)</code>, <code>lerp(a, b, t)</code> (number or color),{' '}
                <code>min(a, b)</code>, <code>max(a, b)</code>, <code>sin(rad)</code>,{' '}
                <code>cos(rad)</code>, <code>abs(x)</code>.
              </p>
            </div>

            <div className="guide-section">
              <strong>4. Variables (Exact Types &amp; Ranges)</strong>
              <div className="guide-grid">
                <div>
                  <span className="guide-subtitle">Lyrics</span>
                  <ul>
                    <li><code>connector</code>, <code>emphasis</code>, <code>normal</code>: bool tier</li>
                    <li><code>active</code>, <code>past</code>, <code>upcoming</code>: bool timing</li>
                    <li><code>first</code>, <code>last</code>: bool word position in phrase</li>
                    <li><code>word_idx</code> / <code>word_count</code> / <code>word_t</code> (<code>0..1</code>)</li>
                    <li><code>char_idx</code> / <code>char_count</code> / <code>char_t</code> (<code>0..1</code>, enables per-char mode!)</li>
                    <li><code>line_idx</code>: integer line index</li>
                  </ul>
                </div>
                <div>
                  <span className="guide-subtitle">Visualizer Bars &amp; Shared Audio</span>
                  <ul>
                    <li><code>bar_idx</code> (<code>0..bar_count-1</code>), <code>bar_count</code> (<code>16..128</code>)</li>
                    <li><code>bar_t</code> (<code>0.0..1.0</code> around shape/wave)</li>
                    <li><code>freq</code> (bar energy <code>0..~1</code>), <code>rms</code> (overall loudness)</li>
                    <li><code>bass</code>, <code>mid</code>, <code>high</code>, <code>beat</code> (<code>0..1.5</code>)</li>
                    <li><code>time</code> (playback seconds), <code>album_primary</code>, <code>album_secondary</code></li>
                  </ul>
                </div>
              </div>
            </div>

            <div className="guide-section">
              <strong>5. Property Specifications (Accepted Values, Ranges &amp; Defaults)</strong>
              <div className="guide-grid">
                <div>
                  <span className="guide-subtitle">Lyrics Properties</span>
                  <ul>
                    <li><code>type</code>: <code>solid</code> | <code>neon</code> | <code>gradient</code> (def <code>solid</code>)</li>
                    <li><code>color</code>: any Color (def tier white/accent)</li>
                    <li><code>transparency</code>: <code>0.0</code> opaque .. <code>1.0</code> invisible (def <code>0.0</code>)</li>
                    <li><code>opacity</code>: <code>0.0</code> .. <code>1.0</code> (alternative to transparency)</li>
                    <li><code>border</code>: contour stroke px <code>0..12</code> (def <code>0</code>)</li>
                    <li><code>border-color</code>: any Color (def text color when border &gt; 0)</li>
                    <li><code>background-color</code>: per-character Color (def transparent)</li>
                    <li><code>background-transparency</code>: <code>0.0</code> opaque .. <code>1.0</code> invisible (def <code>1.0</code>)</li>
                    <li><code>padding</code> / <code>border-radius</code>: px <code>0..24</code> / <code>0..32</code> (def <code>2</code> / <code>4</code>)</li>
                    <li><code>glow</code> / <code>glow-color</code>: <code>0..2.0</code> (def <code>0</code>, <code>1</code> in neon) / Color</li>
                    <li><code>shadow</code> / <code>blur</code>: <code>0..2.0</code> (def <code>0</code>) / <code>0..4.0</code> (def <code>0</code>)</li>
                    <li><code>size</code>: multiplier <code>0.1..4.0</code> (&gt;4 = px)</li>
                    <li><code>font-family</code>, <code>weight</code> (<code>100..900</code> or <code>thin..black</code>), <code>italic</code> (bool), <code>letter-spacing</code> (em <code>-0.5..2</code>)</li>
                    <li><code>text-case</code>: <code>upper</code>|<code>lower</code>|<code>capitalize</code>|<code>none</code>; <code>text-decoration</code>: <code>underline</code>|<code>overline</code>|<code>strike</code>|<code>italic</code></li>
                    <li><code>direction</code>: <code>auto</code>|<code>ltr</code>|<code>rtl</code>; <code>anim</code>: <code>spring</code>|<code>fade</code>|<code>slide-up</code>|<code>typewriter</code>|<code>bounce</code></li>
                    <li><code>rotation</code> (deg), <code>skew</code> (<code>-1.5..1.5</code>), <code>mirrored</code> (<code>x</code>|<code>y</code>|<code>xy</code>), <code>offset-x</code>/<code>offset-y</code> (px)</li>
                  </ul>
                </div>
                <div>
                  <span className="guide-subtitle">Visualizer Bar Properties</span>
                  <ul>
                    <li><code>color</code>: base bar Color (def <code>album_primary</code>)</li>
                    <li><code>tip-color</code>: bar tip Color (def <code>album_secondary</code>)</li>
                    <li><code>height</code> / <code>scale</code>: height multiplier <code>0.05..4.0</code> (def <code>1.0</code>)</li>
                    <li><code>width</code>: thickness multiplier <code>0.2..4.0</code> (def <code>1.0</code>)</li>
                    <li><code>transparency</code> / <code>opacity</code>: <code>0.0..1.0</code> (def transparent=<code>0</code> / opacity=<code>1</code>)</li>
                    <li><code>glow</code>: intensity multiplier <code>0.0..3.0</code> (def <code>1.0</code>)</li>
                    <li><code>shape</code>: <code>capsule</code>|<code>sharp</code>|<code>dots</code>|<code>needle</code>|<code>ribbon</code></li>
                    <li><code>direction</code>: <code>outward</code>|<code>inward</code>|<code>mirror</code></li>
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
