import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

// Reads the real theme, so changing a colour in tokens.css is checked here.
const css = readFileSync(new URL('./styles/tokens.css', import.meta.url), 'utf8');

function block(selector: string): Record<string, string> {
	const start = css.indexOf(selector);
	const body = css.slice(css.indexOf('{', start) + 1, css.indexOf('}', start));
	return Object.fromEntries(
		[...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1]!, m[2]!.trim()])
	);
}

const light = block(':root {');
const themes = {
	light,
	dark: { ...light, ...block(":root[data-theme='dark'] {") },
	'dark (system)': { ...light, ...block(":root:not([data-theme='light']) {") }
};

type Rgb = [number, number, number];

function color(theme: Record<string, string>, name: string, behind: Rgb = [0, 0, 0]): Rgb {
	let v = theme[name] ?? '';
	while (v.startsWith('var(')) v = theme[v.slice(4, -1)] ?? '';
	if (v.startsWith('#')) return [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16)) as Rgb;
	const [r, g, b, a] = v.match(/[\d.]+/g)!.map(Number) as [number, number, number, number];
	return [r, g, b].map((c, i) => c * a + behind[i]! * (1 - a)) as Rgb;
}

function luminance(rgb: Rgb): number {
	const [r, g, b] = rgb.map((c) => {
		const s = c / 255;
		return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	}) as Rgb;
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: Rgb, b: Rgb): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
	return (hi + 0.05) / (lo + 0.05);
}

const pairs: [text: string, background: string][] = [
	['--warning-ink', '--warning-soft'],
	['--success-ink', '--success-soft'],
	['--coral-ink', '--coral-soft'],
	['--accent', '--accent-soft'],
	['--teal', '--teal-soft'],
	['--text-muted', '--bg-sunken'],
	['--text-faint', '--bg-panel'],
	['--text-faint', '--bg']
];

describe.each(Object.entries(themes))('%s theme', (_, theme) => {
	it.each(pairs)('%s on %s is readable (4.5:1)', (text, background) => {
		const panel = color(theme, '--bg-panel');
		const ratio = contrast(color(theme, text), color(theme, background, panel));
		expect(ratio).toBeGreaterThanOrEqual(4.5);
	});
});
