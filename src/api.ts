import { invoke, isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { listen } from '@tauri-apps/api/event'

export type Kind = 'document' | 'image' | 'video' | 'software' | 'music' | 'other'
export type Mode = 'smart' | 'rules' | 'preview'
export interface Route {
  kind: Kind
  root: string
  folder: string
  enabled: boolean
  auto: boolean
}
export interface Topic {
  source: string
  anchor: string
  exclude: string
  extensions: string
  root: string
  folder: string
  rename: boolean
  enabled: boolean
}
export interface Config {
  sources: string[]
  routes: Route[]
  topics: Topic[]
  excluded: string[]
  mode: Mode
  readContent: boolean
  useHistory: boolean
  keepIndex: boolean
  autoIndex: boolean
  mediaTags: boolean
  reportStyle: 'adaptive' | 'company' | 'year' | 'short'
  smartNames: boolean
  graceSecs: number
  tray: boolean
  reduceMotion: boolean
}
export interface Place {
  name: string
  path: string
  available: boolean
}
export type AutoStage = 'writing' | 'waiting' | 'checking' | 'paused' | 'blocked' | 'conflict' | 'suggested'
export type AutoCondition =
  | 'downloading'
  | 'waiting_download'
  | 'checking'
  | 'paused'
  | 'download_unverified'
  | 'missed'
  | 'type_not_authorized'
  | 'preview_only'
  | 'risky'
  | 'conflict'
  | 'needs_review'
  | 'protected'
  | 'held'
  | 'waiting_temp'
export type AutoActionId =
  | 'preview_old'
  | 'view_scope'
  | 'adjust_scope'
  | 'open_pending'
  | 'progress'
  | 'resume'
  | 'check_sources'
  | 'locate'
  | 'undo'
  | 'conflicts'
export type AutoFocusKind =
  | 'stopped'
  | 'writing'
  | 'waiting'
  | 'checking'
  | 'scope'
  | 'conflict'
  | 'blocked'
  | 'done'
  | 'legacy'
  | 'idle'
export type AutoHaltKind = 'interrupted' | 'log_error' | 'paused' | 'watch_lost' | 'source_unavailable'
export interface AutoAction {
  id: AutoActionId
  label: string
}
export interface AutoSource {
  path: string
  name: string
  watching: boolean
  available: boolean
  reason: string
}
export interface AutoTopic {
  anchor: string
  extensions: string
  root: string
  folder: string
  rename: boolean
}
export interface AutoScope {
  mode: Mode
  modeName: string
  autoAllowed: boolean
  summary: string
  sources: AutoSource[]
  autoKinds: Kind[]
  suggestKinds: Kind[]
  topics: AutoTopic[]
  graceSecs: number
  conditions: string[]
}
export interface AutoFile {
  id: string
  name: string
  from: string
  to: string | null
  kind: Kind
  stage: AutoStage
  condition: AutoCondition
  reason: string
  remaining: number
  actions: AutoAction[]
}
export interface AutoDone {
  entryId: string
  name: string
  destination: string
  destinationName: string
  place: string
  kind: Kind
  time: number
  canUndo: boolean
}
export interface AutoFocus {
  kind: AutoFocusKind
  title: string
  detail: string
  remaining: number
  itemId: string | null
  actions: AutoAction[]
}
export interface AutoHalt {
  kind: AutoHaltKind
  reason: string
}
export interface AutoSort {
  caption: string
  scope: AutoScope
  halt: AutoHalt | null
  focus: AutoFocus
  items: AutoFile[]
  last: AutoDone | null
  legacyFiles: number
}
export type GuideActionId =
  | 'open_preview'
  | 'try_lab'
  | 'inject'
  | 'locate'
  | 'search_old'
  | 'undo'
  | 'review_conflict'
  | 'finish_guide'
export interface GuideAction {
  id: GuideActionId
  label: string
}
export interface GuideState {
  version: number
  status: 'not_started' | 'skipped' | 'completed'
  dismissed: boolean
  skipped: boolean
  completed: boolean
  legacy: boolean
  located: boolean
  searched: boolean
  step:
    | 'welcome'
    | 'yield'
    | 'lab_download'
    | 'preview_old'
    | 'empty_inbox'
    | 'archived'
    | 'restored'
    | 'conflict'
  title: string
  detail: string
  actions: GuideAction[]
  entryId: string | null
  oldName: string
  newName: string
  place: string
  restoredPlace: string
  destination: string
  source: string
}
export interface Item {
  existing: boolean
  id: string
  name: string
  from: string
  to: string | null
  kind: Kind
  reason: string
  condition?: AutoCondition
  insight: {
    title: string
    tone?: string
    mediaFolder?: string
    origin: string
    topic: string
    evidence: string
    bundle: string
    suggestion: string
    conflict: boolean
    uncertain: boolean
  }
  group: string
  state: 'ready' | 'review' | 'protected' | 'waiting' | 'conflict' | 'held'
  size: number
  directory: boolean
  scope: string
  automatic: boolean
  remaining: number
  previewVersion: string
  identity: string
}
export interface PreviewResult {
  kind: 'image' | 'text' | 'pdf'
  mime?: string
  data?: string
  text?: string
  encoding?: string
  truncated?: boolean
  width?: number
  height?: number
  pages?: number
  limit?: number
}
export interface Entry {
  id: string
  batch: string
  source: string
  destination: string
  kind: Kind
  reason: string
  group: string
  project?: string
  heading?: string
  tone?: string
  time: number
  automatic: boolean
  status: 'moved' | 'undone' | 'conflict' | 'restoring' | 'prepared'
  note: string
  directory: boolean
  size: number
  reverted: number | null
  undoError?: string
  undoCause?: 'occupied' | 'changed' | 'tree_changed' | 'digest_changed' | 'companion' | 'read_permission'
  undoFailedAt?: number | null
}
export interface IndexStatus {
  phase: 'idle' | 'running' | 'paused' | 'finished'
  processed: number
  total: number
  skipped: number
  saved: number
}
export interface Scan {
  remaining: number
  indexed: number
  items: Item[]
  total: number
  folders: number
  ignored: number
  warnings: string[]
  token: string
}
export interface BatchProgress {
  processed: number
  total: number
  done: number
}
export interface Report {
  stopped: number
  done: number
  issues: string[]
  batch: string
}
export interface Snapshot {
  build: {
    version: string
    edition: 'standard' | 'lite' | 'custom'
    debug: boolean
    arch: string
    revision: string | null
  }
  indexing: IndexStatus
  config: Config
  draft: { config: Config; step: number } | null
  places: Place[]
  active: boolean
  paused: boolean
  lab: boolean
  ocr: string[]
  vision: boolean
  paddle: boolean
  semantic: boolean
  semanticError: string | null
  entries: Entry[]
  inbox: Item[]
  notices: string[]
  protectedDirs: number
  oldFiles: number
  activated: number
  revision: number
  waiting: number
  sampleReady: boolean
  autoStart: boolean
  autoSort: AutoSort | null
  guide: GuideState
  previewReads?: number
}
export const native = isTauri()
export const frame = native ? getCurrentWindow() : null
export const call = <T = void>(op: string, args: Record<string, unknown> = {}) => {
  if (!native) return Promise.reject(new Error('请从 拾序 · Sift 桌面程序打开，浏览器无法访问文件。'))
  return invoke<T>('request', { req: { op, ...args } })
}
export const subscribeBatch = (handler: (p: BatchProgress) => void) =>
  listen<BatchProgress>('sift-batch', (e) => handler(e.payload))
export const subscribeIndex = (handler: (p: IndexStatus) => void) =>
  listen<IndexStatus>('sift-index', (event) => handler(event.payload))
export const subscribe = (handler: () => void) => listen('sift-change', handler)
export const basename = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p
export const dirname = (p: string) => p.replace(/[\\/][^\\/]*$/, '')
export const join = (...parts: string[]) =>
  parts
    .filter(Boolean)
    .join('\\')
    .replace(/[\\/]+/g, '\\')
export const readable = (p: string, s: Snapshot) => {
  const place = s.places
    .filter((a) => a.path && (p === a.path || p.startsWith(a.path + '\\')))
    .sort((a, b) => b.path.length - a.path.length)[0]
  return (place ? place.name + p.slice(place.path.length) : p).replace(/[\\/]+/g, ' / ')
}
export const bytes = (v: number) =>
  v < 1024
    ? v + ' B'
    : v < 1048576
      ? Math.round(v / 1024) + ' KB'
      : v < 1073741824
        ? (v / 1048576).toFixed(1) + ' MB'
        : (v / 1073741824).toFixed(2) + ' GB'
export const formatTime = (m: number) =>
  new Date(m).toLocaleString('zh-CN', {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  })
export const errText = (e: unknown) => (e instanceof Error ? e.message : String(e))
export const modeNames: Record<Mode, string> = { smart: '尽量自动', rules: '规则自动', preview: '逐批预览' }
export const canSelect = (item: Item) =>
  !item.directory && !!item.to && (item.state === 'ready' || item.state === 'review' || item.state === 'held')
export const canBulkSelect = (item: Item) =>
  canSelect(item) && item.state !== 'held' && !item.insight.conflict && !item.insight.uncertain
// A label alone can span different source permissions and destination folders.
export const batchKey = (i: Item) =>
  i.group && i.to ? JSON.stringify([i.group, dirname(i.from).toLowerCase(), dirname(i.to).toLowerCase()]) : ''
export const statusNames: Record<Item['state'], string> = {
  ready: '可归档',
  review: '待核对',
  protected: '受保护',
  waiting: '等待中',
  held: '保持原位',
  conflict: '需处理',
}
export function stampName(d: Entry) {
  return basename(d.source) === basename(d.destination)
    ? basename(d.source)
    : basename(d.source) + ' → ' + basename(d.destination)
}
