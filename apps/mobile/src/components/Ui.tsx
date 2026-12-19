import type { ReactNode } from 'react';
import {
	ActivityIndicator,
	Pressable,
	RefreshControl,
	ScrollView,
	StyleSheet,
	Text,
	View,
	type StyleProp,
	type ViewStyle
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import type { VerificationState } from '../lib/api';
import { VERIFICATION_LABELS } from '../lib/format';
import { radius, space, TOUCH, useTheme } from '../lib/theme';

export function Screen({
	children,
	scroll = true,
	refreshing,
	onRefresh,
	style,
	padded = true
}: {
	children: ReactNode;
	scroll?: boolean;
	refreshing?: boolean;
	onRefresh?: () => void;
	style?: StyleProp<ViewStyle>;
	padded?: boolean;
}) {
	const t = useTheme();
	const insets = useSafeAreaInsets();
	const inner = [padded && { padding: space.lg, paddingBottom: space.xl + insets.bottom }, style];
	if (!scroll) {
		return <View style={[{ flex: 1, backgroundColor: t.bg }, inner]}>{children}</View>;
	}
	return (
		<ScrollView
			style={{ flex: 1, backgroundColor: t.bg }}
			contentContainerStyle={inner}
			refreshControl={
				onRefresh ? (
					<RefreshControl
						refreshing={!!refreshing}
						onRefresh={onRefresh}
						tintColor={t.accent}
					/>
				) : undefined
			}
		>
			{children}
		</ScrollView>
	);
}

export function H1({ children }: { children: ReactNode }) {
	const t = useTheme();
	return <Text style={[styles.h1, { color: t.text }]}>{children}</Text>;
}
export function H2({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
	const t = useTheme();
	return <Text style={[styles.h2, { color: t.text }, style as never]}>{children}</Text>;
}
export function Muted({ children, small }: { children: ReactNode; small?: boolean }) {
	const t = useTheme();
	return (
		<Text style={{ color: t.muted, fontSize: small ? 12 : 14, lineHeight: small ? 16 : 20 }}>
			{children}
		</Text>
	);
}
export function Body({ children }: { children: ReactNode }) {
	const t = useTheme();
	return <Text style={{ color: t.text, fontSize: 15, lineHeight: 21 }}>{children}</Text>;
}

export function Card({
	children,
	onPress,
	style,
	accessibilityLabel
}: {
	children: ReactNode;
	onPress?: () => void;
	style?: StyleProp<ViewStyle>;
	accessibilityLabel?: string;
}) {
	const t = useTheme();
	const base = [styles.card, { backgroundColor: t.panel, borderColor: t.border }, style];
	if (!onPress) return <View style={base}>{children}</View>;
	return (
		<Pressable
			onPress={onPress}
			accessibilityRole="button"
			accessibilityLabel={accessibilityLabel}
			style={({ pressed }) => [base, pressed && { opacity: 0.85 }]}
		>
			{children}
		</Pressable>
	);
}

export type BadgeTone = 'neutral' | 'accent' | 'teal' | 'coral' | 'success' | 'warning';

export function Badge({ children, tone = 'neutral' }: { children: ReactNode; tone?: BadgeTone }) {
	const t = useTheme();
	const colors: Record<BadgeTone, { bg: string; fg: string }> = {
		neutral: { bg: t.sunken, fg: t.muted },
		accent: { bg: t.accentSoft, fg: t.accent },
		teal: { bg: t.tealSoft, fg: t.teal },
		coral: { bg: t.coralSoft, fg: t.coral },
		success: { bg: 'rgba(47,158,107,0.16)', fg: t.success },
		warning: { bg: 'rgba(228,162,27,0.18)', fg: t.warning }
	};
	const c = colors[tone];
	return (
		<View style={[styles.badge, { backgroundColor: c.bg }]}>
			<Text style={{ color: c.fg, fontSize: 11, fontWeight: '700', letterSpacing: 0.3 }}>
				{children}
			</Text>
		</View>
	);
}

export function verificationTone(state: VerificationState): BadgeTone {
	switch (state) {
		case 'EXPERT_VERIFIED':
			return 'success';
		case 'COMMUNITY_REVIEWED':
		case 'USER_CONFIRMED':
			return 'teal';
		case 'REJECTED':
			return 'coral';
		default:
			return 'warning';
	}
}

/** Always visible wherever an AI or user claim appears. */
export function VerificationBadge({ state }: { state: VerificationState }) {
	return <Badge tone={verificationTone(state)}>{VERIFICATION_LABELS[state]}</Badge>;
}

export function Button({
	title,
	onPress,
	kind = 'primary',
	disabled,
	busy,
	accessibilityLabel
}: {
	title: string;
	onPress: () => void;
	kind?: 'primary' | 'secondary' | 'danger' | 'ghost';
	disabled?: boolean;
	busy?: boolean;
	accessibilityLabel?: string;
}) {
	const t = useTheme();
	const bg =
		kind === 'primary'
			? t.accent
			: kind === 'danger'
				? t.coralSoft
				: kind === 'ghost'
					? 'transparent'
					: t.panel;
	const fg = kind === 'primary' ? t.accentContrast : kind === 'danger' ? t.danger : t.text;
	return (
		<Pressable
			onPress={onPress}
			disabled={disabled || busy}
			accessibilityRole="button"
			accessibilityLabel={accessibilityLabel ?? title}
			accessibilityState={{ disabled: !!disabled || !!busy, busy: !!busy }}
			style={({ pressed }) => [
				styles.button,
				{
					backgroundColor: bg,
					borderColor: kind === 'secondary' ? t.border : 'transparent'
				},
				(disabled || busy) && { opacity: 0.5 },
				pressed && { opacity: 0.8 }
			]}
		>
			{busy ? (
				<ActivityIndicator color={fg} />
			) : (
				<Text style={{ color: fg, fontWeight: '600', fontSize: 15 }}>{title}</Text>
			)}
		</Pressable>
	);
}

export function Loading({ label = 'Loading…' }: { label?: string }) {
	const t = useTheme();
	return (
		<View style={styles.center} accessibilityRole="progressbar" accessibilityLabel={label}>
			<ActivityIndicator color={t.accent} />
			<Muted>{label}</Muted>
		</View>
	);
}

export function EmptyState({
	title,
	description,
	action
}: {
	title: string;
	description?: string;
	action?: ReactNode;
}) {
	const t = useTheme();
	return (
		<View style={styles.center}>
			<View style={[styles.glyph, { backgroundColor: t.accentSoft }]}>
				<Text style={{ fontSize: 22 }}>🐠</Text>
			</View>
			<Text style={[styles.h2, { color: t.text, textAlign: 'center' }]}>{title}</Text>
			{description ? (
				<Text style={{ color: t.muted, textAlign: 'center', lineHeight: 20 }}>
					{description}
				</Text>
			) : null}
			{action}
		</View>
	);
}

export function ErrorView({ message, onRetry }: { message: string; onRetry?: () => void }) {
	const t = useTheme();
	return (
		<View
			style={[styles.errorBox, { borderColor: t.danger, backgroundColor: t.coralSoft }]}
			accessibilityRole="alert"
		>
			<Text style={{ color: t.danger, fontWeight: '600' }}>Something went wrong</Text>
			<Text style={{ color: t.text, marginTop: 4 }}>{message}</Text>
			{onRetry ? (
				<View style={{ marginTop: space.sm, alignSelf: 'flex-start' }}>
					<Button title="Try again" kind="secondary" onPress={onRetry} />
				</View>
			) : null}
		</View>
	);
}

export function StaleNotice({ storedAt }: { storedAt: number | null }) {
	const t = useTheme();
	if (!storedAt) return null;
	return (
		<Text style={{ color: t.warning, fontSize: 12, marginBottom: space.sm }}>
			Showing cached data from {new Date(storedAt).toLocaleString()}.
		</Text>
	);
}

export function StatTile({ label, value, hint }: { label: string; value: string; hint?: string }) {
	const t = useTheme();
	return (
		<View style={[styles.tile, { backgroundColor: t.panel, borderColor: t.border }]}>
			<Text
				style={{
					color: t.muted,
					fontSize: 12,
					textTransform: 'uppercase',
					letterSpacing: 0.6
				}}
			>
				{label}
			</Text>
			<Text style={{ color: t.text, fontSize: 24, fontWeight: '700', marginTop: 2 }}>
				{value}
			</Text>
			{hint ? <Text style={{ color: t.faint, fontSize: 12 }}>{hint}</Text> : null}
		</View>
	);
}

export function Row({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
	return <View style={[styles.row, style]}>{children}</View>;
}

export function KV({ label, value }: { label: string; value: ReactNode }) {
	const t = useTheme();
	return (
		<View style={styles.kv}>
			<Text style={{ color: t.muted, fontSize: 13, flex: 1 }}>{label}</Text>
			{typeof value === 'string' || typeof value === 'number' ? (
				<Text style={{ color: t.text, fontSize: 13, flex: 2, textAlign: 'right' }}>
					{value}
				</Text>
			) : (
				<View style={{ flex: 2, alignItems: 'flex-end' }}>{value}</View>
			)}
		</View>
	);
}

export function Divider() {
	const t = useTheme();
	return (
		<View
			style={{
				height: StyleSheet.hairlineWidth,
				backgroundColor: t.border,
				marginVertical: space.md
			}}
		/>
	);
}

const styles = StyleSheet.create({
	h1: { fontSize: 26, fontWeight: '700', letterSpacing: -0.3, marginBottom: space.sm },
	h2: { fontSize: 17, fontWeight: '600', marginBottom: space.xs },
	card: { borderWidth: 1, borderRadius: radius.lg, padding: space.md, marginBottom: space.md },
	badge: {
		paddingHorizontal: 8,
		paddingVertical: 3,
		borderRadius: radius.pill,
		alignSelf: 'flex-start'
	},
	button: {
		minHeight: TOUCH,
		paddingHorizontal: space.lg,
		borderRadius: radius.md,
		borderWidth: 1,
		alignItems: 'center',
		justifyContent: 'center'
	},
	center: {
		alignItems: 'center',
		justifyContent: 'center',
		padding: space.xl,
		gap: space.sm,
		minHeight: 160
	},
	glyph: {
		width: 52,
		height: 52,
		borderRadius: 26,
		alignItems: 'center',
		justifyContent: 'center'
	},
	errorBox: {
		borderWidth: 1,
		borderRadius: radius.md,
		padding: space.md,
		marginBottom: space.md
	},
	tile: { flex: 1, minWidth: 140, borderWidth: 1, borderRadius: radius.lg, padding: space.md },
	row: { flexDirection: 'row', alignItems: 'center', gap: space.sm, flexWrap: 'wrap' },
	kv: { flexDirection: 'row', justifyContent: 'space-between', paddingVertical: 5, gap: space.sm }
});
