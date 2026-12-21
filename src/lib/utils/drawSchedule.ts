/** A frame this close to its deadline is drawn, so timing jitter doesn't drop frames. */
const TOLERANCE_MS = 2;

/**
 * Caps an animation loop at `fps` draws a second. The returned function takes each animation
 * frame's timestamp and says whether to draw on it.
 *
 * The deadline advances by a fixed step, so the long-run rate matches `fps` at any display
 * refresh rate (skipping frames that come too soon would turn 45 fps into 30 on a 60 Hz
 * display). After a gap of more than one step it starts over, so a stalled or hidden window
 * gets one draw, not a catch-up burst.
 */
export function createDrawSchedule(fps: number): (now: number) => boolean {
  const interval = 1000 / fps;
  let next = 0;
  return (now) => {
    if (now < next - TOLERANCE_MS) return false;
    next = next + interval > now ? next + interval : now + interval;
    return true;
  };
}
