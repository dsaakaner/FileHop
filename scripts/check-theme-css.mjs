// Static guard for the theme tokens and text colors in the desktop UI.
//
// The 0.2.2 regression happened because the theme variables lived inside a
// <svelte:head><style> block. Svelte does not compile that block, so
// `:global(...)` reached the browser verbatim and every `var(--text-*)`
// resolved to an empty value. This script compiles the component the same way
// Vite does and fails when that class of regression comes back.

import { readFileSync } from 'node:fs';
import { compile } from 'svelte/compiler';

const componentPath = 'src/routes/+page.svelte';
const source = readFileSync(componentPath, 'utf8');
const { css } = compile(source, { filename: '+page.svelte', generate: 'client', css: 'external' });
const compiled = css?.code ?? '';
const errors = [];

if (compiled.includes(':global(')) {
    errors.push('compiled CSS contains ":global(" - move the rule into the component <style> block');
}

const themeTokens = ['--bg-app', '--bg-panel', '--text-main', '--text-muted', '--text-accent', '--border-color'];
for (const theme of ['theme-light', 'theme-dark']) {
    const rule = compiled.match(new RegExp(`\\.${theme}\\s*\\{([^}]*)\\}`));
    if (!rule) {
        errors.push(`compiled CSS is missing the .${theme} token block`);
        continue;
    }
    for (const token of themeTokens) {
        if (!rule[1].includes(`${token}:`)) {
            errors.push(`.${theme} is missing ${token}`);
        }
    }
}

// Text that used to fall back to the browser default must keep an explicit
// color rule. These selectors are checked in the source because Svelte adds
// hashes and :where() wrappers to the compiled selectors.
const styleStart = source.lastIndexOf('<style>');
const styleEnd = source.lastIndexOf('</style>');
if (styleStart === -1 || styleEnd === -1 || styleEnd < styleStart) {
    errors.push('component <style> block not found');
} else {
    const styleSource = source.slice(styleStart + '<style>'.length, styleEnd);
    const coloredSelectors = [
        '.panel h2',
        '.nav-menu button',
        '.toggle-container button',
        '.empty-title',
        '.empty-subtitle',
        '.troubleshoot summary',
        '.value',
        '.progress-header',
        '.toast',
        '.send-item-main',
        '.send-item-name',
        '.send-item-state',
        '.device-name',
        '.clipboard-indicator'
    ];
    for (const selector of coloredSelectors) {
        const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        const rule = new RegExp(`${escaped}\\s*\\{[^}]*\\bcolor\\s*:`);
        if (!rule.test(styleSource)) {
            errors.push(`${selector} has no explicit color rule`);
        }
    }
}

if (errors.length > 0) {
    console.error('Theme CSS guard failed:');
    for (const error of errors) {
        console.error(` - ${error}`);
    }
    process.exit(1);
}

console.log('Theme CSS guard passed.');
