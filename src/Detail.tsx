import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Eye, EyeOff, FolderOpen } from 'lucide-react'
import { call, errText, bytes, type Item, type PreviewResult, type Snapshot } from './api'
import { previewBlockedReason, previewCaption, previewDataUrl } from './preview'
import { IconBtn, KindIcon, Overlay } from './ui'

// Content preview is mounted only after the user opens it. It asks the engine
// for this one file (id + preview version), keeps bytes in memory only, and
// releases the lease when closed, switched or invalidated.
export function ContentPreview({
  item,
  s,
  onCollapse,
}: {
  item: Item
  s: Snapshot
  onCollapse?: () => void
}) {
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
    call<PreviewResult>('preview', { id, version }).then(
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
      void call('release_preview', { id, version }).catch(() => {})
    }
  }, [id, version, blocked])
  const caption = state.status === 'ready' ? previewCaption(state.result) : ''
  const src = state.status === 'ready' ? previewDataUrl(state.result) : ''
  return (
    <div className="content-preview">
      <div className="preview-head">
        <span>
          <Eye size={15} strokeWidth={1.8} />
          查看内容
        </span>
        <small>只读预览 · 不识别、不改名、不移动</small>
        {onCollapse && (
          <button className="plain" onClick={onCollapse}>
            <EyeOff size={15} />
            收起预览
          </button>
        )}
      </div>
      {state.status === 'loading' && (
        <div className="preview-box preview-loading" role="status">
          <span className="load-orbit" />
          正在只读读取原件…
        </div>
      )}
      {state.status === 'error' && (
        <div className="preview-box preview-error" role="alert">
          <strong>无法查看内容</strong>
          <p>{state.error}</p>
          <small>原件没有改动，可以继续查看整理方案或定位原件。</small>
        </div>
      )}
      {state.status === 'ready' && (
        <>
          <p className="preview-meta">
            <span>{caption}</span>
            <span>{bytes(item.size)}</span>
          </p>
          {state.result.kind === 'text' ? (
            <>
              <pre className="preview-text">{state.result.text}</pre>
              {state.result.truncated && (
                <p className="preview-note">
                  文件较长，只显示开头 {Math.round((state.result.limit ?? 32768) / 1024)}{' '}
                  KiB，后面内容没有读取，原件保持不变。
                </p>
              )}
            </>
          ) : (
            <>
              <div className="preview-frame">
                <img className="preview-image" src={src} alt={`${item.name} 的内容预览`} />
              </div>
              <p className="preview-note">
                {state.result.kind === 'pdf'
                  ? '只渲染 PDF 第一页，不解密、不执行文档内脚本，不翻页。'
                  : '等比缩略图，长边不超过 1280 像素。'}
                仅在本机内存中显示，不写入磁盘。
              </p>
            </>
          )}
        </>
      )}
    </div>
  )
}

// Shared detail shell for 存量预览 and 归档前确认清单. 「整理方案」 and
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
  const [tab, setTab] = useState<'plan' | 'content'>('plan')
  return (
    <Overlay title={item.directory ? '文件夹详情' : '文件详情'} close={close}>
      <div className="detail-title">
        <KindIcon kind={item.kind} size={25} folder={item.directory} />
        <strong>{item.name}</strong>
        <IconBtn label="定位原件" icon={FolderOpen} onClick={locate} />
      </div>
      <div className="detail-tabs" role="tablist" aria-label="文件详情">
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'plan'}
          className={tab === 'plan' ? 'selected' : ''}
          onClick={() => setTab('plan')}
        >
          整理方案
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === 'content'}
          className={tab === 'content' ? 'selected' : ''}
          onClick={() => setTab('content')}
        >
          查看内容
        </button>
      </div>
      {tab === 'plan' ? (
        <div className="detail-plan" role="tabpanel" aria-label="整理方案">
          {plan}
        </div>
      ) : (
        <div className="detail-content" role="tabpanel" aria-label="查看内容">
          <ContentPreview item={item} s={s} onCollapse={() => setTab('plan')} />
        </div>
      )}
      {actions}
    </Overlay>
  )
}
