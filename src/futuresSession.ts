import type { FuturesIntraday } from "./api";

const DAY_SECONDS = 86_400;

export function futuresSession(trend?: FuturesIntraday | null) {
  const points = trend?.points ?? [];
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return undefined;

  // Keep intraday breaks. A50 can span a weekend within one session.
  let closedSeconds = 0;
  const positions = points.map(({ time }, index) => {
    const gap = index === 0 ? 0 : time - points[index - 1].time;
    closedSeconds += Math.floor(gap / DAY_SECONDS) * DAY_SECONDS;
    return { elapsed: time - first.time - closedSeconds, breakBefore: gap > 5 * 60 };
  });
  const end = Math.max(last.time, trend?.sessionEnd ?? last.time);
  return {
    first, last, end, points, positions,
    duration: end - first.time - closedSeconds
  };
}

export type FuturesSession = NonNullable<ReturnType<typeof futuresSession>>;

// ECharts leaves null points blank. Insert one at each feed break so the
// two adjoining samples retain their true positions without connecting.
export function sessionValues(session: FuturesSession, values: (number | null)[]) {
  return session.positions.flatMap(({ elapsed, breakBefore }, index) => {
    const point = [elapsed, values[index], index];
    if (!breakBefore) return [point];
    const gap = (session.positions[index - 1].elapsed + elapsed) / 2;
    return [[gap, null, null], point];
  });
}
