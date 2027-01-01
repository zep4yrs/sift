import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Box,
  Check,
  ChevronDown,
  FileText,
  Folder,
  History,
  Image,
  LayoutGrid,
  Minus,
  Music2,
  Search,
  Settings,
  Square,
  SquarePlay,
  X,
  ScanText,
  FolderOpen,
  Pause,
  Play,
  ShieldCheck,
  Undo2,
  SquareStack,
  LoaderCircle,
  Trash2,
} from 'lucide-react'
import type { LucideIcon } from 'lucide-react'
import type { ButtonHTMLAttributes, ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { useLayoutEffect, useRef } from 'react'
import { frame, type Kind, type Snapshot } from './api'
export {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Box,
  Check,
  ChevronDown,
  FileText,
  Folder,
  History,
  Image,
  LayoutGrid,
  Minus,
  Music2,
  Search,
  Settings,
  Square,
  SquarePlay,
  X,
  ScanText,
  FolderOpen,
  Pause,
  Play,
  ShieldCheck,
  Undo2,
  SquareStack,
  LoaderCircle,
  Trash2,
}
export type Glyph = LucideIcon
export const kinds: Kind[] = ['document', 'image', 'video', 'software', 'music', 'other']
export const icons: Record<Kind, Glyph> = {
  document: FileText,
  image: Image,
  video: SquarePlay,
  software: Box,
  music: Music2,
  other: LayoutGrid,
}
export const labels: Record<Kind, string> = {
  document: '文档',
  image: '图片',
  video: '视频',
  software: '软件',
  music: '音乐',
  other: '其他',
}
export const colors: Record<Kind, string> = {
  document: '#194dff',
  image: '#00b95a',
  video: '#b737ff',
  software: '#fa493e',
  music: '#ff8200',
  other: '#00b8ac',
}
export function KindIcon({
  kind,
  size = 22,
  folder = false,
}: {
  kind: Kind
  size?: number
  folder?: boolean
}) {
  const Icon = folder ? Folder : icons[kind]
  return <Icon size={size} color={folder ? '#c98b17' : colors[kind]} strokeWidth={1.8} />
}
export function IconBtn({
  icon: Icon,
  label,
  size = 20,
  className = '',
  ...props
}: { icon: Glyph; label: string; size?: number } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button {...props} aria-label={label} title={label} className={'icon-btn ' + className}>
      <Icon size={size} strokeWidth={1.85} />
    </button>
  )
}
export function Switch({
  on,
  toggle,
  label,
  disabled = false,
}: {
  on: boolean
  toggle: (on: boolean) => void
  label: string
  disabled?: boolean
}) {
  return (
    <button
      className="toggle"
      disabled={disabled}
      aria-checked={on}
      type="button"
      role="switch"
      aria-label={label}
      onClick={() => toggle(!on)}
    >
      <span />
    </button>
  )
}
export function Checkmark({ on, partial = false }: { on: boolean; partial?: boolean }) {
  return (
    <span aria-hidden="true" className={'checkmark ' + (on || partial ? 'selected' : '')}>
      {on ? <Check size={13} strokeWidth={3} /> : partial ? <Minus size={13} strokeWidth={3} /> : null}
    </span>
  )
}
export function Brand({ home }: { home: () => void }) {
  return (
    <button className="brand" aria-label="返回圆环" title="拾序 · Sift" onClick={home}>
      <span>Sift</span>
      <i />
      <em>拾序</em>
    </button>
  )
}
export type Page = 'home' | 'setup' | 'history' | 'search' | 'review' | 'pending' | 'prefs'
export function Titlebar({
  page,
  state,
  onPage,
  onBack,
  onClose,
}: {
  page: Page
  state: Snapshot
  onPage: (p: Page) => void
  onBack: () => void
  onClose: () => void
}) {
  return (
    <header className="titlebar" data-tauri-drag-region>
      <Brand home={onBack} />
      {state.lab && <div className="lab-sigil">体验区</div>}
      <div className="drag" data-tauri-drag-region onDoubleClick={() => frame?.toggleMaximize()} />
      <nav className="commands" aria-label="工作台">
        {page !== 'setup' && state.active && (
          <>
            <IconBtn
              icon={Search}
              className={page === 'search' ? 'current' : ''}
              label="搜索文件  Ctrl+K"
              onClick={() => onPage('search')}
            />
            <IconBtn
              icon={History}
              label="整理历史"
              className={page === 'history' ? 'current' : ''}
              onClick={() => onPage('history')}
            />
            <IconBtn
              icon={Settings}
              label="设置"
              className={page === 'prefs' ? 'current' : ''}
              onClick={() => onPage('prefs')}
            />
          </>
        )}
        {page !== 'setup' && !state.active && (
          <IconBtn icon={Settings} label="首次设置" onClick={() => onPage('setup')} />
        )}
        {page === 'setup' && (
          <button className="plain setup-leave" onClick={onBack}>
            保存并返回
          </button>
        )}
      </nav>
      <span className="split" />
      <nav className="windows" aria-label="窗口">
        <IconBtn label="最小化" icon={Minus} size={17} onClick={() => frame?.minimize()} />
        <IconBtn label="最大化或还原" icon={Square} size={14} onClick={() => frame?.toggleMaximize()} />
        <IconBtn
          label={state.active && state.config.tray ? '最小化到托盘' : '关闭'}
          icon={X}
          size={18}
          className="close"
          onClick={onClose}
        />
      </nav>
    </header>
  )
}
export function Overlay({
  title,
  children,
  close,
  wide = false,
}: {
  title: string
  children: ReactNode
  close: () => void
  wide?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  // Close while the dialog is still attached so the browser can return focus
  // to its trigger. Passive cleanup runs after the portal has been removed.
  useLayoutEffect(() => {
    const d = ref.current
    if (!d) return
    d.showModal()
    return () => d.close()
  }, [])
  return createPortal(
    <dialog
      ref={ref}
      className={'dialog' + (wide ? ' wide' : '')}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      onMouseDown={(e) => {
        if (e.target === ref.current) close()
      }}
      aria-label={title}
    >
      <div className="dialog-inside">
        <div className="dialog-head">
          <h2>{title}</h2>
          <IconBtn label="关闭对话框" icon={X} onClick={close} />
        </div>
        {children}
      </div>
    </dialog>,
    document.body,
  )
}
export function Empty({
  heading,
  detail,
  children,
}: {
  heading: string
  detail: string
  children?: ReactNode
}) {
  return (
    <div className="empty">
      <div className="empty-symbol">
        <Check size={23} />
      </div>
      <strong>{heading}</strong>
      <p>{detail}</p>
      {children}
    </div>
  )
}
export type Task = <T>(
  label: string,
  work: () => Promise<T>,
  finished?: (v: T) => void,
) => Promise<T | undefined>
export interface AppProps {
  s: Snapshot
  go: (page: Page, filter?: string) => void
  task: Task
  notify: (message: string) => void
  refresh: () => Promise<void>
}
