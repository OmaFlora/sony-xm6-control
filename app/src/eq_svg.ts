/**
 * Genera el SVG de la curva suavizada Catmull-Rom para el ecualizador de 10 bandas
 * del Sony WH-1000XM6 (-6..=+6 dB, 31 Hz .. 16 kHz).
 */
export function buildEqCurveSvg(bandsDb: number[]): string {
  const safeBands =
    bandsDb.length === 10
      ? bandsDb.map((v) => Math.max(-6, Math.min(6, Math.round(v))))
      : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

  const w = 640;
  const h = 160;
  const padX = 32;
  const padY = 18;
  const stepX = (w - padX * 2) / (safeBands.length - 1);

  const pts = safeBands.map((db, i) => ({
    x: padX + i * stepX,
    y: padY + ((6 - db) / 12) * (h - padY * 2),
  }));

  let path = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[Math.max(0, i - 1)];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[Math.min(pts.length - 1, i + 2)];
    const c1x = p1.x + (p2.x - p0.x) / 6;
    const c1y = p1.y + (p2.y - p0.y) / 6;
    const c2x = p2.x - (p3.x - p1.x) / 6;
    const c2y = p2.y - (p3.y - p1.y) / 6;
    path += ` C ${c1x.toFixed(1)} ${c1y.toFixed(1)}, ${c2x.toFixed(1)} ${c2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }

  const zeroY = padY + (6 / 12) * (h - padY * 2);
  const area = `${path} L ${pts[pts.length - 1].x.toFixed(1)} ${zeroY.toFixed(1)} L ${pts[0].x.toFixed(1)} ${zeroY.toFixed(1)} Z`;

  const grid = [-6, -3, 0, 3, 6]
    .map((db) => {
      const y = padY + ((6 - db) / 12) * (h - padY * 2);
      const stroke = db === 0 ? "var(--md-outline-variant)" : "var(--xm6-grid)";
      const dash = db === 0 ? 'stroke-dasharray="4 4"' : "";
      const label = db > 0 ? `+${db}` : `${db}`;
      return `
        <line x1="${padX}" y1="${y.toFixed(1)}" x2="${w - padX}" y2="${y.toFixed(1)}" stroke="${stroke}" ${dash} stroke-width="1" />
        <text x="4" y="${(y + 4).toFixed(1)}" font-size="12" fill="var(--md-on-surface-variant)" class="tabular">${label}</text>`;
    })
    .join("");

  const dots = pts
    .map(
      (p) =>
        `<circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="4.8" fill="var(--md-primary)" stroke="var(--md-surface-container)" stroke-width="2.2" />`
    )
    .join("");

  return `
    <svg viewBox="0 0 ${w} ${h}" class="eq-svg" role="img" aria-label="Curva de ecualización de 10 bandas">
      <defs>
        <linearGradient id="xm6EqGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--md-primary)" stop-opacity="0.32" />
          <stop offset="100%" stop-color="var(--md-primary)" stop-opacity="0.02" />
        </linearGradient>
      </defs>
      ${grid}
      <path d="${area}" fill="url(#xm6EqGrad)" />
      <path d="${path}" fill="none" stroke="var(--md-primary)" stroke-width="2.8" stroke-linecap="round" />
      ${dots}
    </svg>`;
}
