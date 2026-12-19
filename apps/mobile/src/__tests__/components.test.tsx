import { fireEvent, render, screen } from '@testing-library/react-native';
import { Button, EmptyState, ErrorView, VerificationBadge } from '../components/Ui';
import { TrackOverlay } from '../components/TrackOverlay';

jest.mock('react-native-safe-area-context', () => ({
	useSafeAreaInsets: () => ({ top: 0, bottom: 0, left: 0, right: 0 })
}));

describe('UI components', () => {
	it('always labels AI claims as unverified and reviewed ones distinctly', async () => {
		await render(
			<>
				<VerificationBadge state="AI_UNVERIFIED" />
				<VerificationBadge state="EXPERT_VERIFIED" />
			</>
		);
		expect(screen.getByText('AI · unverified')).toBeTruthy();
		expect(screen.getByText('Expert verified')).toBeTruthy();
	});

	it('renders empty and error states with a working retry', async () => {
		const retry = jest.fn();
		await render(
			<>
				<EmptyState title="No dives synced yet" description="Sync from the desktop." />
				<ErrorView message="boom" onRetry={retry} />
			</>
		);
		expect(screen.getByText('No dives synced yet')).toBeTruthy();
		await fireEvent.press(screen.getByText('Try again'));
		expect(retry).toHaveBeenCalledTimes(1);
	});

	it('disables buttons while busy', async () => {
		const press = jest.fn();
		await render(<Button title="Save" onPress={press} busy />);
		await fireEvent.press(screen.getByRole('button'));
		expect(press).not.toHaveBeenCalled();
	});

	it('draws a track label only while the track is on screen', async () => {
		const tracks = [
			{
				id: 't1',
				label: 'Turtle',
				keyframes: [
					{ t_s: 5, bbox: [0.1, 0.1, 0.2, 0.2] as [number, number, number, number] },
					{ t_s: 8, bbox: [0.2, 0.1, 0.2, 0.2] as [number, number, number, number] }
				]
			}
		];
		const { rerender } = await render(
			<TrackOverlay
				tracks={tracks}
				time={6}
				viewWidth={320}
				viewHeight={180}
				videoWidth={1920}
				videoHeight={1080}
			/>
		);
		expect(screen.getByTestId('overlay-t1')).toBeTruthy();
		await rerender(
			<TrackOverlay
				tracks={tracks}
				time={30}
				viewWidth={320}
				viewHeight={180}
				videoWidth={1920}
				videoHeight={1080}
			/>
		);
		expect(screen.queryByTestId('overlay-t1')).toBeNull();
		await rerender(
			<TrackOverlay tracks={tracks} time={6} viewWidth={320} viewHeight={180} mode="none" />
		);
		expect(screen.queryByTestId('overlay-t1')).toBeNull();
	});
});
