import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

const css = readFileSync(new URL('./ioconfig.css', import.meta.url), 'utf8');

it('animates wire flow on the shared motion scale and stops under reduced motion', () => {
  expect(css).toMatch(/\.ioc__wire-flow\s*\{[^}]*stroke-dasharray: 2 10;/);
  expect(css).toContain('animation: ioc-wire-flow calc(1s * var(--ok-ms)) linear infinite;');
  expect(css).toMatch(/@keyframes ioc-wire-flow\s*\{\s*to\s*\{\s*stroke-dashoffset: -12;\s*\}\s*\}/);
  expect(css).toContain('@media (prefers-reduced-motion: reduce) { .ioc__wire-flow { animation: none; } }');
  expect(css).toMatch(/\.ioc__wire-flow\s*\{[^}]*pointer-events: none;/);
});

it('keeps canvas geometry on the tokens the pure geometry relies on', () => {
  // geometry.ts: CARD_W 300 with border-box, 24px grid, jacks centred on the card edges.
  expect(css).toMatch(/\.ioc__card\s*\{[^}]*width: 300px;/);
  expect(css).toContain('background-size: var(--ok-s-6) var(--ok-s-6);');
  expect(css).toContain('.ioc__port[data-dir="in"] .ioc__jack { left: calc(-1 * var(--ok-s-5) - 8px); }');
  expect(css).toContain('.ioc__port[data-dir="out"] .ioc__jack { right: calc(-1 * var(--ok-s-5) - 8px); }');
});

it('covers the content below the real titlebar like the onboarding cover', () => {
  expect(css).toMatch(/\.ioc-cover\s*\{[^}]*--ioc-top: 44px;[^}]*z-index: 4;/);
  expect(css).toContain('.ioc-cover[data-platform="win"] { --ioc-top: 48px; }');
});

it('centres the entry pill with the translate property so the :active scale cannot shift it', () => {
  const entry = css.match(/\.ioc-entry\s*\{([^}]*)\}/)?.[1] ?? '';
  expect(entry).toContain('translate: -50% 0;');
  expect(entry).not.toContain('transform');
});

it('keeps wire colours and hit areas on the shared palette', () => {
  expect(css).toMatch(/\.ioc__wire\[data-kind="audio"\]\s*\{\s*stroke: var\(--ok-accent\);/);
  expect(css).toMatch(/\.ioc__wire\[data-kind="mic"\]\s*\{\s*stroke: var\(--ok-info\);/);
  expect(css).toMatch(/\.ioc__wire-hit\s*\{[^}]*pointer-events: stroke;/);
  expect(css).toMatch(/\.ioc__jack\[data-drop="relay"\]\s*\{\s*box-shadow: inset 0 0 0 2px var\(--ok-danger\);/);
});
