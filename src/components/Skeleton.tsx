export function Spinner() {
  return <span className="spin" aria-hidden />;
}

export function Skeleton({ h = 16, w = "100%", r = 8 }: { h?: number; w?: number | string; r?: number }) {
  return <span className="bone" style={{ height: h, width: w, borderRadius: r }} aria-hidden />;
}
