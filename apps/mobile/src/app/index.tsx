import { Redirect } from 'expo-router';
import { Loading, Screen } from '@/components/Ui';
import { useAuth } from '@/lib/auth';

export default function Index() {
	const { status } = useAuth();
	if (status === 'loading') {
		return (
			<Screen scroll={false} style={{ justifyContent: 'center' }}>
				<Loading label="Restoring your session…" />
			</Screen>
		);
	}
	return <Redirect href={status === 'signedIn' ? '/(tabs)/log' : '/login'} />;
}
