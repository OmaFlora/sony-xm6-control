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
  const h = 172;
  const padX = 36;
  const padY = 20;
  const stepX = (w - padX * 2) / (safeBands.length - 1);

  const pts = safeBands.map((db, i) => ({
    x: padX + i * stepX,
    y: padY + ((6 - db) / 12) * (h - padY * 2),
    db,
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
  const bottomY = h - padY;
  const areaZero = `${path} L ${pts[pts.length - 1].x.toFixed(1)} ${zeroY.toFixed(1)} L ${pts[0].x.toFixed(1)} ${zeroY.toFixed(1)} Z`;
  const areaFull = `${path} L ${pts[pts.length - 1].x.toFixed(1)} ${bottomY.toFixed(1)} L ${pts[0].x.toFixed(1)} ${bottomY.toFixed(1)} Z`;

  const verticalGuides = pts
    .map(
      (p) =>
        `<line x1="${p.x.toFixed(1)}" y1="${padY}" x2="${p.x.toFixed(1)}" y2="${bottomY}" stroke="var(--xm6-grid)" stroke-width="1" stroke-opacity="0.65" />`
    )
    .join("");

  const grid = [-6, -3, 0, 3, 6]
    .map((db) => {
      const y = padY + ((6 - db) / 12) * (h - padY * 2);
      const isZero = db === 0;
      const stroke = isZero ? "var(--md-outline)" : "var(--xm6-grid)";
      const opacity = isZero ? "0.65" : "1";
      const dash = isZero ? 'stroke-dasharray="5 5"' : "";
      const label = db > 0 ? `+${db}` : `${db}`;
      const labelFill = isZero ? "var(--md-on-surface)" : "var(--md-on-surface-variant)";
      const labelWeight = isZero ? "700" : "500";
      return `
        <line x1="${padX}" y1="${y.toFixed(1)}" x2="${w - padX}" y2="${y.toFixed(1)}" stroke="${stroke}" stroke-opacity="${opacity}" ${dash} stroke-width="${isZero ? "1.3" : "1"}" />
        <text x="5" y="${(y + 4).toFixed(1)}" font-size="11.5" font-weight="${labelWeight}" fill="${labelFill}" class="tabular">${label}</text>`;
    })
    .join("");

  const dots = pts
    .map((p, i) => {
      const nodeColor =
        i <= 2
          ? "var(--md-primary)"
          : i <= 6
            ? "var(--md-secondary, var(--md-primary))"
            : "var(--md-tertiary, var(--md-ok))";
      const radius = p.db === 0 ? "4.6" : "5.4";
      return `<circle cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="${radius}" fill="${nodeColor}" stroke="var(--md-surface-container)" stroke-width="2.4" />`;
    })
    .join("");

  return `
    <svg viewBox="0 0 ${w} ${h}" class="eq-svg" role="img" aria-label="Curva de ecualización de 10 bandas">
      <defs>
        <linearGradient id="xm6EqStroke" x1="0%" y1="0%" x2="100%" y2="0%">
          <stop offset="0%" stop-color="var(--md-primary)" />
          <stop offset="52%" stop-color="var(--md-secondary, var(--md-primary))" />
          <stop offset="100%" stop-color="var(--md-tertiary, var(--md-ok))" />
        </linearGradient>
        <linearGradient id="xm6EqAreaGrad" x1="0%" y1="0%" x2="100%" y2="100%">
          <stop offset="0%" stop-color="var(--md-primary)" stop-opacity="0.38" />
          <stop offset="50%" stop-color="var(--md-secondary, var(--md-primary))" stop-opacity="0.24" />
          <stop offset="100%" stop-color="var(--md-tertiary, var(--md-ok))" stop-opacity="0.16" />
        </linearGradient>
        <linearGradient id="xm6EqAmbientFill" x1="0%" y1="0%" x2="0%" y2="100%">
          <stop offset="0%" stop-color="var(--md-primary)" stop-opacity="0.14" />
          <stop offset="65%" stop-color="var(--md-tertiary, var(--md-ok))" stop-opacity="0.06" />
          <stop offset="100%" stop-color="var(--md-tertiary, var(--md-ok))" stop-opacity="0" />
        </linearGradient>
      </defs>
      ${verticalGuides}
      ${grid}
      <path d="${areaFull}" fill="url(#xm6EqAmbientFill)" />
      <path d="${areaZero}" fill="url(#xm6EqAreaGrad)" />
      <path d="${path}" fill="none" stroke="url(#xm6EqStroke)" stroke-width="8" stroke-opacity="0.18" stroke-linecap="round" stroke-linejoin="round" />
      <path d="${path}" fill="none" stroke="url(#xm6EqStroke)" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round" />
      ${dots}
    </svg>`;
}
