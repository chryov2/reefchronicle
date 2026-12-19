import * as AuthSession from 'expo-auth-session';
import * as Crypto from 'expo-crypto';
import * as SecureStore from 'expo-secure-store';
import * as WebBrowser from 'expo-web-browser';
import {
	createContext,
	useCallback,
	useContext,
	useEffect,
	useMemo,
	useRef,
	useState,
	type ReactNode
} from 'react';
import { Platform } from 'react-native';
import { ApiError, createApi, unwrap, type Api, type Me } from './api';
import {
	OIDC_CLIENT_ID,
	OIDC_ISSUER_URL,
	OIDC_REDIRECT_PATH,
	OIDC_REDIRECT_SCHEME,
	OIDC_SCOPES
} from './config';
import { decodeJwtPayload, needsRefresh, tokensFromResponse, type StoredTokens } from './pkce';

WebBrowser.maybeCompleteAuthSession();

const TOKEN_KEY = 'reefchronicle.tokens';

interface AuthState {
	status: 'loading' | 'signedOut' | 'signedIn';
	me: Me | null;
	tokens: StoredTokens | null;
	error: string | null;
}

export interface AuthContextValue extends AuthState {
	api: Api;
	getToken: () => Promise<string | null>;
	signIn: () => Promise<void>;
	signOut: () => Promise<void>;
	refreshMe: () => Promise<void>;
	canSignIn: boolean;
	/** Subject claim from the ID/access token (for "who am I" without a network call). */
	subject: string | null;
}

const AuthContext = createContext<AuthContextValue | null>(null);

async function loadTokens(): Promise<StoredTokens | null> {
	try {
		const raw =
			Platform.OS === 'web'
				? globalThis.localStorage?.getItem(TOKEN_KEY)
				: await SecureStore.getItemAsync(TOKEN_KEY);
		return raw ? (JSON.parse(raw) as StoredTokens) : null;
	} catch {
		return null;
	}
}

async function saveTokens(t: StoredTokens | null): Promise<void> {
	try {
		if (Platform.OS === 'web') {
			if (t) globalThis.localStorage?.setItem(TOKEN_KEY, JSON.stringify(t));
			else globalThis.localStorage?.removeItem(TOKEN_KEY);
			return;
		}
		if (t) await SecureStore.setItemAsync(TOKEN_KEY, JSON.stringify(t));
		else await SecureStore.deleteItemAsync(TOKEN_KEY);
	} catch {
		/* storage unavailable: session lives in memory only */
	}
}

export function AuthProvider({ children }: { children: ReactNode }) {
	const discovery = AuthSession.useAutoDiscovery(OIDC_ISSUER_URL);
	const redirectUri = useMemo(
		() =>
			AuthSession.makeRedirectUri({ scheme: OIDC_REDIRECT_SCHEME, path: OIDC_REDIRECT_PATH }),
		[]
	);
	const [state, setState] = useState<AuthState>({
		status: 'loading',
		me: null,
		tokens: null,
		error: null
	});
	const tokensRef = useRef<StoredTokens | null>(null);
	const refreshing = useRef<Promise<string | null> | null>(null);

	const [request, , promptAsync] = AuthSession.useAuthRequest(
		{
			clientId: OIDC_CLIENT_ID,
			redirectUri,
			scopes: OIDC_SCOPES,
			usePKCE: true,
			responseType: AuthSession.ResponseType.Code
		},
		discovery
	);

	const setTokens = useCallback(async (t: StoredTokens | null) => {
		tokensRef.current = t;
		await saveTokens(t);
	}, []);

	const refreshTokens = useCallback(async (): Promise<string | null> => {
		const current = tokensRef.current;
		if (!current?.refreshToken || !discovery?.tokenEndpoint) return null;
		if (refreshing.current) return refreshing.current;
		refreshing.current = (async () => {
			try {
				const res = await AuthSession.refreshAsync(
					{ clientId: OIDC_CLIENT_ID, refreshToken: current.refreshToken },
					discovery
				);
				const next = tokensFromResponse({
					access_token: res.accessToken,
					refresh_token: res.refreshToken ?? current.refreshToken,
					id_token: res.idToken,
					expires_in: res.expiresIn
				});
				await setTokens(next);
				return next.accessToken;
			} catch {
				await setTokens(null);
				setState((s) => ({ ...s, status: 'signedOut', me: null, tokens: null }));
				return null;
			} finally {
				refreshing.current = null;
			}
		})();
		return refreshing.current;
	}, [discovery, setTokens]);

	const getToken = useCallback(async (): Promise<string | null> => {
		const t = tokensRef.current;
		if (!t) return null;
		if (needsRefresh(t)) return refreshTokens();
		return t.accessToken;
	}, [refreshTokens]);

	const api = useMemo(() => createApi(getToken), [getToken]);

	const refreshMe = useCallback(async () => {
		try {
			const me = (await unwrap(api.GET('/me'))) as Me;
			setState((s) => ({
				...s,
				status: 'signedIn',
				me,
				tokens: tokensRef.current,
				error: null
			}));
		} catch (e) {
			if (e instanceof ApiError && e.isAuth) {
				await setTokens(null);
				setState({ status: 'signedOut', me: null, tokens: null, error: null });
			} else {
				// Offline with stored tokens: stay signed in with cached identity.
				setState((s) => ({
					...s,
					status: tokensRef.current ? 'signedIn' : 'signedOut',
					tokens: tokensRef.current,
					error: e instanceof Error ? e.message : String(e)
				}));
			}
		}
	}, [api, setTokens]);

	// Restore a previous session.
	useEffect(() => {
		let active = true;
		(async () => {
			const stored = await loadTokens();
			if (!active) return;
			tokensRef.current = stored;
			if (!stored) {
				setState({ status: 'signedOut', me: null, tokens: null, error: null });
				return;
			}
			await refreshMe();
		})();
		return () => {
			active = false;
		};
	}, [refreshMe]);

	const signIn = useCallback(async () => {
		if (!request || !discovery?.tokenEndpoint) {
			setState((s) => ({ ...s, error: 'The sign-in service is not reachable yet.' }));
			return;
		}
		setState((s) => ({ ...s, error: null }));
		const result = await promptAsync();
		if (result.type !== 'success') {
			if (result.type === 'error') {
				setState((s) => ({ ...s, error: result.error?.message ?? 'Sign-in failed' }));
			}
			return;
		}
		try {
			const res = await AuthSession.exchangeCodeAsync(
				{
					clientId: OIDC_CLIENT_ID,
					code: result.params.code ?? '',
					redirectUri,
					extraParams: { code_verifier: request.codeVerifier ?? '' }
				},
				discovery
			);
			await setTokens(
				tokensFromResponse({
					access_token: res.accessToken,
					refresh_token: res.refreshToken,
					id_token: res.idToken,
					expires_in: res.expiresIn
				})
			);
			await refreshMe();
		} catch (e) {
			setState((s) => ({
				...s,
				error: e instanceof Error ? e.message : 'Token exchange failed'
			}));
		}
	}, [request, discovery, promptAsync, redirectUri, setTokens, refreshMe]);

	const signOut = useCallback(async () => {
		await setTokens(null);
		setState({ status: 'signedOut', me: null, tokens: null, error: null });
	}, [setTokens]);

	const subject = useMemo(() => {
		const t = state.tokens?.idToken ?? state.tokens?.accessToken;
		const sub = t ? decodeJwtPayload(t)?.sub : null;
		return typeof sub === 'string' ? sub : null;
	}, [state.tokens]);

	const value: AuthContextValue = {
		...state,
		api,
		getToken,
		signIn,
		signOut,
		refreshMe,
		canSignIn: !!request && !!discovery,
		subject
	};
	return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
	const ctx = useContext(AuthContext);
	if (!ctx) throw new Error('useAuth must be used inside AuthProvider');
	return ctx;
}

/** SHA-256 for PKCE helpers when used outside expo-auth-session. */
export const sha256 = (input: string) =>
	Crypto.digest(Crypto.CryptoDigestAlgorithm.SHA256, new TextEncoder().encode(input));
