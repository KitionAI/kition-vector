/**
 * The font files (under `fonts/`, copied from kition-fonts by `scripts/build-engine.sh`) the editor
 * gives the engine once a drawing's text has a character none of its faces covers (the engine's
 * `wantsFonts`), in this order: Chinese, then Korean, so what the Chinese face draws stays in it.
 */
export const LAZY_FONTS = ['droid-sans-fallback/DroidSansFallbackFull.ttf', 'nanum-gothic/NanumGothic-Regular.ttf']
