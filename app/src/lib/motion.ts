/**
 * Constantes centralizadas de animación para Sony WH-1000XM6 Control.
 * Todas las transiciones de interfaz y librerías de animación están unificadas a 400 ms.
 */

export const ANIMATION_MS = 400;
export const ANIMATION_SEC = 0.4;
export const ANIMATION_EASE_CSS = "cubic-bezier(0.2, 0, 0, 1)";
export const ANIMATION_EASE_TUPLE = [0.2, 0, 0, 1] as const;

/** Configuración de temporización de 400 ms para `@number-flow/react`. */
export const NUMBER_FLOW_TIMING: EffectTiming = {
  duration: ANIMATION_MS,
  easing: ANIMATION_EASE_CSS,
};

export const NUMBER_FLOW_OPACITY_TIMING: EffectTiming = {
  duration: ANIMATION_MS,
  easing: "ease-out",
};

/** Transición estándar de 400 ms para Framer Motion. */
export const MOTION_TRANSITION = {
  duration: ANIMATION_SEC,
  ease: ANIMATION_EASE_TUPLE,
} as const;
