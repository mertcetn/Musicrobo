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
            <div>
              <strong>Rule Syntax</strong>
              <p className="mono">
                property = expr if condition; expr if condition; fallback else
              </p>
              <p>
                Functions: <code>randint(a, b)</code>, <code>randfloat(a, b)</code>,{' '}
                <code>rgb(r,g,b)</code>, <code>rgba(r,g,b,a)</code>, <code>#rrggbb</code>,{' '}
                <code>clamp</code>, <code>lerp</code>, <code>sin</code>, <code>cos</code>,{' '}
                <code>abs</code>
              </p>
            </div>
            <div>
              <strong>Conditions &amp; Audio Variables</strong>
              <p>
                Lyrics: <code>connector</code>, <code>emphasis</code>, <code>normal</code>,{' '}
                <code>active</code>, <code>past</code>, <code>upcoming</code>, <code>first</code>,{' '}
                <code>last</code>, <code>word_idx</code>, <code>line_idx</code>
              </p>
              <p>
                Shared Audio: <code>bar_idx</code>, <code>bar_count</code>, <code>freq</code>,{' '}
                <code>rms</code>, <code>bass</code>, <code>mid</code>, <code>high</code>,{' '}
                <code>beat</code>, <code>time</code>, <code>album_primary</code>,{' '}
                <code>album_secondary</code>
              </p>
            </div>
            <div>
              <strong>Supported Properties</strong>
              <p>
                Lyrics: <code>type</code> (solid/neon/gradient), <code>color</code>,{' '}
                <code>transparency</code> (1 + <code>border</code> gives crisp hollow outlines),{' '}
                <code>border</code>, <code>border-color</code> (character contour border),{' '}
                <code>glow</code>, <code>glow-color</code>, <code>shadow</code>, <code>blur</code>,{' '}
                <code>size</code>, <code>font-family</code>, <code>weight</code>,{' '}
                <code>italic</code>, <code>letter-spacing</code>, <code>text-case</code>,{' '}
                <code>text-decoration</code>, <code>direction</code> (ltr/rtl/auto),{' '}
                <code>rotation</code>, <code>skew</code>, <code>mirrored</code> (x/y/xy),{' '}
                <code>background-color</code>, <code>background-transparency</code> (per-character
                backdrop, 1 = transparent), <code>border-radius</code>, <code>padding</code>,{' '}
                <code>anim</code> (spring/fade/slide-up/typewriter/bounce).
              </p>
              <p>
                Bars: <code>color</code>, <code>tip-color</code>, <code>height</code>,{' '}
                <code>scale</code>, <code>width</code>, <code>opacity</code>,{' '}
                <code>transparency</code>, <code>glow</code>, <code>shape</code>{' '}
                (capsule/sharp/dots/needle/ribbon), <code>direction</code> (outward/inward/mirror).
              </p>
            </div>
          </div>
        )}
      </section>
    </div>
  );
};
