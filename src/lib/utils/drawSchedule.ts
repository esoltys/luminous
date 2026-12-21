/** A frame this close to its deadline is drawn, so timing jitter doesn't drop frames. */
const TOLERANCE_MS = 2;

/**
 * Caps an animation loop at `fps` draws a second. The returned function takes each animation
 * frame's timestamp and answers whether to draw on it; a `true` uses up that draw, so ask only
 * when ready to draw.
 *
 * The long-run rate matches `fps` at any display refresh rate above it, and a stalled or hidden
 * window gets one draw on return, not a catch-up burst.
 */
export function createDrawSchedule(fps: number): (now: number) => boolean {
  const interval = 1000 / fps;
  let next = 0;
  return (now) => {
    if (now < next - TOLERANCE_MS) return false;
    // Step the deadline rather than restarting it at `now`, which would turn 45 fps into 30
    // on a 60 Hz display. Restart only when more than a whole step behind.
    next = next + interval > now ? next + interval : now + interval;
    return true;
  };
}
