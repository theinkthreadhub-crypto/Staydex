declare const __APP_VERSION__: string

/** App version from package.json, e.g. 0.4.0 */
export const APP_VERSION: string = typeof __APP_VERSION__ === 'string' ? __APP_VERSION__ : 'dev'

/** The one place our brand appears: a small text line at the bottom of every screen. */
export const POWERED_BY = `HoReCa One · v${APP_VERSION}`
