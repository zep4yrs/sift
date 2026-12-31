import type { ReactNode } from 'react'
import { Clock3, FolderCheck, PackageOpen, RotateCcw, TriangleAlert } from 'lucide-react'
import {
  basename,
  dirname,
  readable,
  type AutoActionId,
  type Entry,
  type GuideActionId,
  type Kind,
  type Snapshot,
} from './api'
import { ArrowRight, ArrowUpRight, KindIcon, Pause } from './ui'

type Props = {
  s: Snapshot
  latest?: Entry
  owner: 'guide' | 'automatic' | 'recovery'
  act: (id: AutoActionId) => void
  teach: (id: GuideActionId) => void
  locate: (entry: Entry) => void
}

function Names({ kind, from, to, folder }: { kind: Kind; from: string; to: string; folder?: boolean }) {
  return (
    <>
      <KindIcon kind={kind} folder={folder} />
      {from !== to && (
        <>
          <span title={from}>{from}</span>
          <ArrowRight size={16} />
        </>
      )}
      <strong title={to}>{to}</strong>
    </>
  )
}

export function HomeReceipt({ s, latest, owner, act, teach, locate }: Props) {
  const { guide, autoSort: auto } = s
  const focus = auto?.focus
  const item = focus?.itemId ? auto?.items.find((i) => i.id === focus.itemId) : null
  let title: ReactNode
  let detail: string
  let buttons: ReactNode
  const action = (id: string, label: string, primary: boolean, run: () => void) => (
    <button key={id} className={'plain auto-action' + (primary ? ' accent' : '')} onClick={run}>
      {label}
      {primary && <ArrowRight size={14} />}
    </button>
  )
  if (owner === 'recovery' || (owner === 'guide' && ['archived', 'restored'].includes(guide.step))) {
    buttons = guide.actions.map((a, i) => action(a.id, a.label, i === 0, () => teach(a.id)))
    const entry = s.entries.find((e) => e.id === guide.entryId)
    switch (guide.step) {
      case 'archived':
        title = (
          <Names
            kind={entry?.kind ?? 'other'}
            from={guide.oldName}
            to={guide.newName}
            folder={entry?.directory}
          />
        )
        detail = '已移入「' + guide.place + '」'
        break
      case 'restored':
        title = (
          <>
            <RotateCcw />
            <strong title={guide.oldName}>{guide.oldName}</strong>
          </>
        )
        detail = '已恢复到「' + guide.restoredPlace + '」'
        break
      case 'conflict':
        title = (
          <>
            <TriangleAlert className="attention-icon" />
            <strong>{guide.title}</strong>
          </>
        )
        detail = ''
        break
      default:
        return null
    }
  } else if (item && focus) {
    const busy = ['writing', 'waiting', 'checking'].includes(focus.kind)
    title = (
      <>
        {busy ? <Clock3 className="attention-icon" /> : <KindIcon kind={item.kind} />}
        <strong title={item.name}>{item.name}</strong>
        {busy && <span className="receipt-status">仍在原位</span>}
      </>
    )
    detail = focus.title
  } else if (auto && (focus?.kind === 'scope' || auto.halt?.kind === 'paused')) {
    return (
      <div className="receipt actions-only" data-activity={owner}>
        {auto.focus.actions.map((a, i) =>
          action(a.id, a.id === 'view_scope' ? '调整自动程度' : a.label, i === 0, () => act(a.id)),
        )}
      </div>
    )
  } else if (focus?.kind === 'stopped') {
    title = (
      <>
        <Pause />
        <strong>自动整理已暂停</strong>
      </>
    )
    detail = focus.detail
  } else if (latest) {
    title = (
      <Names
        kind={latest.kind}
        from={basename(latest.source)}
        to={basename(latest.destination)}
        folder={latest.directory}
      />
    )
    detail = '已移入「' + readable(dirname(latest.destination), s) + '」'
    if (auto?.last?.entryId !== latest.id || focus?.kind !== 'done') {
      buttons = action('locate', '定位', true, () => locate(latest))
    }
  } else if (auto?.legacyFiles) {
    title = (
      <>
        <PackageOpen />
        <strong>还有 {auto.legacyFiles} 份旧文件，确认后才会移动</strong>
      </>
    )
    detail = '可先查看建议的名称和去向'
  } else {
    title = (
      <>
        <FolderCheck />
        <strong>已准备好接收新文件</strong>
      </>
    )
    detail = ''
    buttons = (
      <button className="plain auto-action accent" onClick={() => act('view_scope')}>
        查看设置 <ArrowUpRight size={14} />
      </button>
    )
  }
  buttons ??= focus?.actions.map((a, i) =>
    action(a.id, a.id === 'view_scope' ? '查看设置' : a.label, i === 0, () => act(a.id)),
  )
  return (
    <div className="receipt" data-activity={owner}>
      <div className="receipt-name">{title}</div>
      <div className="receipt-path">
        {detail && <span title={detail}>{detail}</span>}
        {buttons}
      </div>
    </div>
  )
}
