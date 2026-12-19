export type Theme = 'system' | 'light' | 'dark';

export interface Toast {
	id: number;
	kind: 'info' | 'success' | 'warning' | 'error';
	title: string;
	detail?: string;
	timeout?: number;
}

const THEME_KEY = 'reefchronicle.theme';

class UiStore {
	theme = $state<Theme>('system');
	toasts = $state<Toast[]>([]);
	sidebarCollapsed = $state(false);
	#nextToast = 1;

	init() {
		try {
			const saved = localStorage.getItem(THEME_KEY) as Theme | null;
			if (saved === 'light' || saved === 'dark' || saved === 'system') this.theme = saved;
		} catch {
			/* storage unavailable */
		}
		this.applyTheme();
	}

	setTheme(theme: Theme) {
		this.theme = theme;
		try {
			localStorage.setItem(THEME_KEY, theme);
		} catch {
			/* ignore */
		}
		this.applyTheme();
	}

	cycleTheme() {
		const order: Theme[] = ['system', 'light', 'dark'];
		this.setTheme(order[(order.indexOf(this.theme) + 1) % order.length] ?? 'system');
	}

	applyTheme() {
		if (typeof document === 'undefined') return;
		const root = document.documentElement;
		if (this.theme === 'system') root.removeAttribute('data-theme');
		else root.setAttribute('data-theme', this.theme);
	}

	toast(
		kind: Toast['kind'],
		title: string,
		detail?: string,
		timeout = kind === 'error' ? 8000 : 4000
	) {
		const id = this.#nextToast++;
		this.toasts = [...this.toasts, { id, kind, title, detail, timeout }];
		if (timeout > 0) setTimeout(() => this.dismiss(id), timeout);
		return id;
	}

	dismiss(id: number) {
		this.toasts = this.toasts.filter((t) => t.id !== id);
	}

	error(e: unknown, title = 'Something went wrong') {
		const detail = e instanceof Error ? e.message : String(e);
		this.toast('error', title, detail);
	}
}

export const ui = new UiStore();
