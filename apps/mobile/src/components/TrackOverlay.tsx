import { useMemo } from 'react';
import { StyleSheet, View } from 'react-native';
import Svg, { Polygon, Rect, Text as SvgText } from 'react-native-svg';
import { boxToPixels, contentRect, polygonPoints, shapeAt, type Keyframe } from '../lib/overlay';
import { palette } from '../lib/theme';

export interface OverlayTrack {
	id: string;
	label: string;
	keyframes: Keyframe[];
	selected?: boolean;
	color?: string;
}

export type OverlayMode = 'outline' | 'fill' | 'bbox' | 'none';

/**
 * Draws track geometry over a video view. Coordinates are normalized to the video frame;
 * the rendered content rect accounts for letterboxing. Pointer events pass through.
 */
export function TrackOverlay({
	tracks,
	time,
	viewWidth,
	viewHeight,
	videoWidth,
	videoHeight,
	mode = 'outline'
}: {
	tracks: OverlayTrack[];
	time: number;
	viewWidth: number;
	viewHeight: number;
	videoWidth?: number;
	videoHeight?: number;
	mode?: OverlayMode;
}) {
	const rect = useMemo(
		() => contentRect(viewWidth, viewHeight, videoWidth ?? 16, videoHeight ?? 9),
		[viewWidth, viewHeight, videoWidth, videoHeight]
	);
	if (mode === 'none' || !viewWidth || !viewHeight) return null;
	return (
		<View style={StyleSheet.absoluteFill} pointerEvents="none">
			<Svg width={viewWidth} height={viewHeight}>
				{tracks.map((track) => {
					const shape = shapeAt(track.keyframes, time);
					if (!shape || shape.presence === 0) return null;
					const color =
						track.color ?? (track.selected ? palette.seafoam300 : palette.ocean300);
					const opacity = shape.presence < 1 ? 0.45 : track.selected ? 1 : 0.8;
					const strokeWidth = track.selected ? 3 : 2;
					const box = shape.bbox ? boxToPixels(rect, shape.bbox) : null;
					const usePolygon =
						mode !== 'bbox' && shape.polygon && shape.polygon.length >= 3;
					return (
						<Svg key={track.id} opacity={opacity} testID={`overlay-${track.id}`}>
							{usePolygon ? (
								<Polygon
									points={polygonPoints(rect, shape.polygon!)}
									stroke={color}
									strokeWidth={strokeWidth}
									fill={mode === 'fill' ? color : 'none'}
									fillOpacity={mode === 'fill' ? 0.28 : 0}
								/>
							) : box ? (
								<Rect
									x={box.x}
									y={box.y}
									width={box.width}
									height={box.height}
									stroke={color}
									strokeWidth={strokeWidth}
									fill={mode === 'fill' ? color : 'none'}
									fillOpacity={mode === 'fill' ? 0.2 : 0}
									rx={4}
								/>
							) : null}
							{box ? (
								<SvgText
									x={box.x + 4}
									y={Math.max(12, box.y - 6)}
									fill={color}
									fontSize={12}
									fontWeight="700"
								>
									{track.label}
								</SvgText>
							) : null}
						</Svg>
					);
				})}
			</Svg>
		</View>
	);
}
