import { useColorScheme } from 'react-native';

/** Ocean palette shared with the desktop tokens (apps/desktop/src/lib/styles/tokens.css). */
export const palette = {
	navy950: '#06121f',
	navy900: '#0a1a2b',
	navy800: '#0f2439',
	navy700: '#163450',
	ocean600: '#1769aa',
	ocean500: '#1f7fd1',
	ocean400: '#3f9ae6',
	ocean300: '#7dbcf0',
	teal500: '#2a8c8a',
	teal400: '#3fb3ad',
	seafoam300: '#8fe3cf',
	seafoam100: '#e0faf3',
	coral600: '#d9573f',
	coral500: '#ef6f5a',
	coral400: '#f58b78',
	sand50: '#f7f9fb',
	sand100: '#eef3f7',
	sand300: '#cfdae5',
	sand400: '#a9b9c9',
	sand500: '#7d8fa3',
	sand600: '#58697c',
	amber500: '#e4a21b',
	green500: '#2f9e6b'
};

export interface Theme {
	dark: boolean;
	bg: string;
	panel: string;
	sunken: string;
	border: string;
	text: string;
	muted: string;
	faint: string;
	accent: string;
	accentSoft: string;
	accentContrast: string;
	teal: string;
	tealSoft: string;
	coral: string;
	coralSoft: string;
	success: string;
	warning: string;
	danger: string;
}

export const light: Theme = {
	dark: false,
	bg: palette.sand50,
	panel: '#ffffff',
	sunken: palette.sand100,
	border: palette.sand300,
	text: '#0b1a2a',
	muted: palette.sand600,
	faint: palette.sand500,
	accent: palette.ocean600,
	accentSoft: '#e3effa',
	accentContrast: '#ffffff',
	teal: palette.teal500,
	tealSoft: palette.seafoam100,
	coral: palette.coral500,
	coralSoft: '#fdeae6',
	success: palette.green500,
	warning: palette.amber500,
	danger: palette.coral600
};

export const dark: Theme = {
	dark: true,
	bg: palette.navy950,
	panel: palette.navy900,
	sunken: '#04101a',
	border: '#1e3348',
	text: '#e6eef6',
	muted: '#9fb1c3',
	faint: '#6c8096',
	accent: palette.ocean400,
	accentSoft: 'rgba(63,154,230,0.18)',
	accentContrast: palette.navy950,
	teal: palette.teal400,
	tealSoft: 'rgba(63,179,173,0.18)',
	coral: palette.coral400,
	coralSoft: 'rgba(245,139,120,0.18)',
	success: '#4cc38a',
	warning: '#f0b43c',
	danger: palette.coral400
};

export function useTheme(): Theme {
	return useColorScheme() === 'dark' ? dark : light;
}

export const space = { xs: 4, sm: 8, md: 12, lg: 16, xl: 24 };
export const radius = { sm: 6, md: 10, lg: 14, pill: 999 };
/** Minimum touch target (WCAG 2.5.5 / platform HIG). */
export const TOUCH = 44;
