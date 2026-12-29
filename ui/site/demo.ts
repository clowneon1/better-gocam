/** Rules for the controls visitors can try. Limits match a HERO12 Black in 16:9. */
export const LENSES = ['Wide', 'SuperView', 'HyperView', 'Linear', 'Linear, leveled', 'Linear, locked'];
export const SIZES: Record<string, number> = { '5.3K': 60, '4K': 120, '1080p': 240 };
export const RATES = [24, 30, 60, 120, 240];
export interface Shot { size: string; fps: number; lens: string }
export const allowed = (size: string, fps: number) => fps <= SIZES[size];
/** Picking a size lowers a frame rate that no longer fits, as the camera does. */
export const pickSize = (s: Shot, size: string): Shot => ({ ...s, size, fps: allowed(size, s.fps) ? s.fps : SIZES[size] });
/** How fast the scene plays back in an ordinary 30 fps video. */
export const speed = (fps: number) => Math.min(1, 30 / fps);
export const note = (fps: number) => (fps === 24 ? 'Film look' : fps === 30 ? 'Normal' : `${fps / 30}× slow motion`);
