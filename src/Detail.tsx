import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { FolderOpen } from 'lucide-react'
import { call, errText, bytes, type Item, type PreviewResult, type Snapshot } from './api'
import { previewBlockedReason, previewCaption, previewDataUrl } from './preview'
import { IconBtn, KindIcon, Overlay } from './ui'

// Content preview is mounted only after the user opens it. It asks the engine
// for this one file (id + preview version), keeps bytes in memory only, and
// releases the lease when closed, switched or invalidated.
function ContentPreview({ item, s }: { item: Item; s: Snapshot }) {
  const blocked = previewBlockedReason(item, s)
  const version = item.previewVersion
  const id = item.id
  const seq = useRef(0)
  const [state, setState] = useState<
    { status: 'loading' } | { status: 'ready'; result: PreviewResult } | { status: 'error'; error: string }
  >({ status: 'loading' })
  useEffect(() => {
    const mine = ++seq.current
    if (blocked) {
      setState({ status: 'error', error: blocked })
      return
    }
    setState({ status: 'loading' })
    let live = true
    const lease = crypto.randomUUID()
    call<PreviewResult>('preview', { id, version, lease }).then(
      (result) => {
        if (live && seq.current === mine) setState({ status: 'ready', result })
      },
      (e) => {
        if (live && seq.current === mine) setState({ status: 'error', error: errText(e) })
      },
    )
    return () => {
      live = false
      if (seq.current === mine) seq.current++
      void call('release_preview', { id, version, lease }).catch(() => {})
    }
  }, [id, version, blocked])
  const caption = state.status === 'ready' ? previewCaption(state.result) : ''
  const src = state.status === 'ready' ? previewDataUrl(state.result) : ''
  return (
    <div className="content-preview">
      {state.status === 'loading' && (
        <div className="preview-box preview-loading" role="status">
          <span className="load-orbit" />
          正在读取原件…
        </div>
      )}
      {state.status === 'error' && (
        <div className="preview-box preview-error" role="alert">
          <strong>无法查看内容</strong>
          <p>{state.error}</p>
        </div>
      )}
      {state.status === 'ready' && (
        <>
          <p className="preview-meta">
            <span>{caption}</span>
            <span>{bytes(item.size)}</span>
          </p>
          {state.result.kind === 'text' ? (
            <pre className="preview-text" tabIndex={0}>
              {state.result.text}
            </pre>
          ) : (
            <div className="preview-frame">
              <img className="preview-image" src={src} alt={item.name + ' 的内容预览'} />
            </div>
          )}
        </>
      )}
    </div>
  )
}

// Shared detail shell for 预览已有文件 and 归档前确认清单. 「整理方案」 and
// 「查看内容」 are explicit tabs; content is collapsed and unread until opened.
export function FileDetail({
  item,
  s,
  close,
  plan,
  actions,
  locate,
}: {
  item: Item
  s: Snapshot
  close: () => void
  plan: ReactNode
  actions?: ReactNode
  locate: () => void
}) {
  const group = useId()
  const tabs = [
    ['plan', '整理方案'],
    ['content', '查看内容'],
  ] as const
  const [tab, setTab] = useState<'plan' | 'content'>('plan')
  return (
    <Overlay wide title={item.directory ? '文件夹详情' : '文件详情'} close={close}>
      <div className="detail-title">
        <KindIcon kind={item.kind} size={25} folder={item.directory} />
        <strong title={item.name}>{item.name}</strong>
        <IconBtn label="定位原件" icon={FolderOpen} onClick={locate} />
      </div>
      <div
        className="filterbar detail-tabs"
        role="tablist"
        aria-label="文件详情"
        onKeyDown={(event) => {
          // Manual activation: arrowing through the tabs must never read an original.
          const buttons = Array.from(event.currentTarget.querySelectorAll('button'))
          const here = buttons.indexOf(event.target as HTMLButtonElement)
          if (here < 0) return
          const next = {
            ArrowRight: (here + 1) % buttons.length,
            ArrowLeft: (here + buttons.length - 1) % buttons.length,
            Home: 0,
            End: buttons.length - 1,
          }[event.key]
          if (next === undefined) return
          event.preventDefault()
          buttons[next].focus()
        }}
      >
        {tabs.map(([key, title]) => (
          <button
            key={key}
            id={group + key}
            type="button"
            role="tab"
            aria-selected={tab === key}
            aria-controls={group + 'panel'}
            tabIndex={tab === key ? 0 : -1}
            className={tab === key ? 'selected' : ''}
            onClick={() => setTab(key)}
          >
            {title}
          </button>
        ))}
      </div>
      <div
        className={'detail-' + tab}
        role="tabpanel"
        id={group + 'panel'}
        aria-labelledby={group + tab}
        tabIndex={0}
        key={tab}
      >
        {tab === 'plan' ? plan : <ContentPreview item={item} s={s} />}
      </div>
      {tab === 'plan' && actions}
    </Overlay>
  )
}
