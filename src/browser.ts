// Browser global build (window.Vela) — batteries-included: the full public
// API plus the bundled providers, as one self-contained IIFE for script-tag
// usage and the playground. The npm entry (`./index`) stays lean.
export * from './index';
export { Mt5Provider } from './data/providers/mt5';
// The drawing color picker — reused by the widget UI for its chart/indicator
// color settings so they share the exact same swatch+opacity control as drawings.
export { buildColorPicker, splitColor, combineColor } from '@luxalgo/vela-ui/color-picker';
