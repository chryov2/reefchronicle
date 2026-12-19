import NetInfo from '@react-native-community/netinfo';
import { useEffect, useState } from 'react';

/** Connectivity flag; `null` until the first reading. */
export function useOnline(): boolean | null {
	const [online, setOnline] = useState<boolean | null>(null);
	useEffect(() => {
		const sub = NetInfo.addEventListener((s) => {
			setOnline(s.isConnected !== false && s.isInternetReachable !== false);
		});
		return () => sub();
	}, []);
	return online;
}
