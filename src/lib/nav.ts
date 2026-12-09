import type { Range } from '../components/DateRange'
import type { Page } from '../components/TopNav'

/** Where a click on a dashboard / Day Book number should land. */
export type NavOpts = {
  tab?: string
  range?: Range
  search?: string
  mode?: string
  source?: string
  report?: string
  /** open this bill's detail */
  open?: string
  /** open this bill on the Counter for editing */
  edit?: string
}
export type Go = (page: Page, opts?: NavOpts) => void
