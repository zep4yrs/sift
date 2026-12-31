import { useEffect, useRef, useState, useCallback } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource-variable/outfit/wght.css'
import './style.css'
import {
  call,
  frame,
  subscribe,
  subscribeIndex,
  errText,
  readable,
  subscribeBatch,
  type BatchProgress,
  dirname,
  batchKey,
  type Snapshot,
  type Config,
  type Item,
  type Report,
  type Topic,
} from './api'
import { Titlebar, ArrowRight, IconBtn, Overlay, Undo2, X, type Page, type Task } from './ui'
import { BatchList } from './Batch'
import { Ring } from './Ring'
import { Home } from './Home'
import { Setup } from './Setup'
import { HistoryPage, ReviewPage } from './Files'
import { Prefs } from './Prefs'
import { kinds, labels } from './ui'

const ambient = kinds.map((kind) => ({ kind, label: labels[kind] }))
type DialogState =
  | { kind: 'commit'; ids: string[]; dir: boolean; after: () => Promise<void>; rows: Item[] }
  | { kind: 'undo'; ids: string[] }
  | { kind: 'report'; report: Report; action: string }
  | { kind: 'error'; message: string }
function App() {
  const [s, setState] = useState<Snapshot | null>(null)
  const [fatal, setFatal] = useState('')
  const [page, setPage] = useState<Page>('home')
  const [scope, setScope] = useState<string>()
  const [dialog, show] = useState<DialogState | null>(null)
  const [batch, setBatch] = useState<BatchProgress | null>(null)
  const [stopping, setStopping] = useState(false)
  const [busy, setBusy] = useState('')
  const [toast, say] = useState('')
  const [wizard, setWizard] = useState<{ step: number; config: Config; topic?: Topic }>()
  const processing = useRef(false)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const draft = useRef<{ config: Config; step: number } | null>(null)
  const revision = useRef(0)
  const notify = useCallback((message: string) => {
    clearTimeout(timer.current)
    say(message)
    timer.current = setTimeout(() => say(''), 3600)
  }, [])
  const refresh = useCallback(async () => {
    const token = ++revision.current
    const data = await call<Snapshot>('state')
    if (token === revision.current) {
      setState(data)
      setFatal('')
    }
  }, [])
  const task: Task = async (label, work, finished) => {
    if (processing.current) return
    processing.current = true
    if (label) {
      clearTimeout(timer.current)
      say('')
      setBusy(label)
    }
    try {
      const result = await work()
      finished?.(result)
      return result
    } catch (e) {
      const message = errText(e)
      if (message.includes('已取消')) notify(message)
      else show({ kind: 'error', message })
    } finally {
      setBusy('')
      setBatch(null)
      setStopping(false)
      processing.current = false
    }
  }
  useEffect(() => {
    const error = (e: unknown) => setFatal(errText(e))
    void refresh().catch(error)
    let stop: (() => void) | undefined
    let stopIndex: (() => void) | undefined
    let alive = true
    let stopBatch: (() => void) | undefined
    void subscribeBatch((value) => {
      if (alive && processing.current) setBatch(value)
    })
      .then((fn) => {
        if (alive) stopBatch = fn
        else fn()
      })
      .catch(() => {})
    void subscribeIndex((indexing) => {
      if (alive) setState((old) => (old ? { ...old, indexing } : old))
    })
      .then((fn) => {
        if (alive) stopIndex = fn
        else fn()
      })
      .catch(() => {})
    void subscribe(() => {
      if (alive) void refresh().catch((e) => notify(errText(e)))
    })
      .then((fn) => {
        if (alive) stop = fn
        else fn()
      })
      .catch(() => {})
    const focus = () => {
      if (!document.hidden && !processing.current) void refresh().catch(error)
    }
    document.addEventListener('visibilitychange', focus)
    return () => {
      alive = false
      stop?.()
      stopIndex?.()
      stopBatch?.()
      document.removeEventListener('visibilitychange', focus)
    }
  }, [])
  const home = async (close = false) => {
    if (page === 'setup' && draft.current) {
      try {
        await call('save_draft', { draft: draft.current })
        await refresh()
      } catch (e) {
        notify(errText(e))
        return
      }
    }
    if (close) {
      await frame?.close()
      return
    }
    setPage('home')
    setScope(undefined)
    setWizard(undefined)
    if (page !== 'setup') void refresh().catch((e) => notify(errText(e)))
  }
  const go = (p: Page, filter?: string) => {
    setScope(filter)
    setPage(p)
    if (p === 'home') {
      draft.current = null
      setWizard(undefined)
    }
  }
  const setup = (step?: number, config?: Config, topic?: Topic) => {
    if (!s) return
    const base = config ?? s.draft?.config ?? s.config
    const at = step ?? s.draft?.step ?? 0
    draft.current = { step: at, config: base }
    setWizard({ step: at, config: base, topic })
    go('setup')
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (document.querySelector('dialog[open]') || busy) return
      if (e.key === 'Escape' && page !== 'home') {
        e.preventDefault()
        void home()
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k' && page !== 'setup' && s?.active) {
        e.preventDefault()
        go('search')
      }
      if (e.key === 'F5') {
        e.preventDefault()
        void refresh()
      }
    }
    document.addEventListener('keydown', key)
    return () => document.removeEventListener('keydown', key)
  }, [page, s, busy])
  if (!s || fatal)
    return (
      <div className="boot">
        <img src="/mark.svg" alt="" />
        <h2>{fatal ? '无法连接本地服务' : '拾序 · Sift'}</h2>
        {fatal ? (
          <>
            <p>{fatal}</p>
            <button className="primary" onClick={() => refresh().catch((e) => setFatal(errText(e)))}>
              重试
            </button>
            <button className="textlink" onClick={() => frame?.close()}>
              关闭
            </button>
          </>
        ) : (
          <p>正在连接本机归档服务</p>
        )}
      </div>
    )
  const leave = () =>
    task(
      '正在返回个人空间',
      async () => {
        await call('leave_lab')
        await refresh()
      },
      () => go('home'),
    )
  const enter = () =>
    task(
      '正在准备独立样本',
      async () => {
        await call('enter_lab')
        await refresh()
      },
      () => {
        go('home')
        notify('体验区内是真实样本，不会接触你的个人文件。')
      },
    )
  const app = { s, go, task, notify, refresh }
  const history = (filter?: string) => go('history', filter)
  const review = (filter?: string) => go('review', filter)
  const undo = (ids: string[]) => show({ kind: 'undo', ids })
  const teach = (t: Topic) => setup(4, s.config, t)
  const approve = (rows: Item[], dir: boolean, after: () => Promise<void>) =>
    show({ kind: 'commit', ids: rows.map((i) => i.id), dir, after, rows })
  const common =
    dialog?.kind === 'commit' &&
    dialog.rows.length >= 2 &&
    batchKey(dialog.rows[0]) &&
    dialog.rows.every((i) => batchKey(i) === batchKey(dialog.rows[0]))
      ? dialog.rows[0]
      : null
  const file = { ...app, scope, undo, history, review, teach, approve }
  const apply = async () => {
    const confirm = dialog
    if (!confirm || !(confirm.kind === 'commit' || confirm.kind === 'undo')) return
    const action = confirm.kind === 'undo' ? '恢复' : '归档'
    show(null)
    setBatch({ processed: 0, total: confirm.ids.length, done: 0 })
    await task(
      '正在核验并' + action,
      async () => {
        const report = await call<Report>(confirm.kind, {
          ids: confirm.ids,
          ...(confirm.kind === 'commit' ? { directory: confirm.dir } : {}),
        })
        if (confirm.kind === 'commit') await confirm.after()
        else await refresh()
        return report
      },
      (report) => {
        if (report.issues.length || report.stopped) show({ kind: 'report', action, report })
        else {
          notify('已' + action + ' ' + report.done + ' 项')
          if (confirm.kind === 'commit') go('home')
        }
      },
    )
  }
  const confirmHome = () => {
    if (processing.current) return
    void home()
  }
  const changePage = (p: Page) => (p === 'setup' ? setup() : go(p))
  return (
    <div
      className={
        'application ' +
        (s.config.reduceMotion ? 'reduce ' : '') +
        (page !== 'home' ? 'inner ' : '') +
        (s.lab ? 'is-lab' : '')
      }
    >
      <Titlebar state={s} page={page} onPage={changePage} onBack={confirmHome} onClose={() => home(true)} />
      {page !== 'home' && (
        <div className="periphery">
          <Ring spokes={ambient} reduced={s.config.reduceMotion} paused={true} />
        </div>
      )}
      {page === 'home' && (
        <Home
          {...app}
          history={history}
          review={review}
          undo={undo}
          setup={setup}
          enter={enter}
          leave={leave}
        />
      )}
      {page === 'setup' && wizard && (
        <Setup
          {...app}
          s={{ ...s, draft: { config: wizard.config, step: wizard.step } }}
          first={wizard.step}
          back={confirmHome}
          record={(v) => {
            draft.current = v
          }}
          initialTopic={wizard.topic}
        />
      )}
      {(page === 'history' || page === 'search') && (
        <HistoryPage {...file} key={page + (scope ?? '')} search={page === 'search'} />
      )}
      {(page === 'review' || page === 'pending') && (
        <ReviewPage {...file} key={page + (scope ?? '')} pending={page === 'pending'} />
      )}
      {page === 'prefs' && (
        <Prefs {...app} setup={setup} leave={leave} initialTab={scope} />
      )}
      {busy && (
        <div className="progress-veil" role="status">
          <div className="busy">
            <span className="load-orbit" />
            {batch && batch.total > 1 ? (
              <div className="batch-progress">
                <strong>
                  {stopping ? '正在完成当前文件' : batch.processed === batch.total ? '正在更新清单' : busy}
                </strong>
                <span>
                  {batch.processed.toLocaleString()} / {batch.total.toLocaleString()}
                </span>
                <progress max={batch.total} value={batch.processed} />
                <small>已完成 {batch.done.toLocaleString()} 项 · 可在整理历史中逐项撤销</small>
                <button
                  className="plain"
                  disabled={stopping || batch.processed === batch.total}
                  onClick={() => {
                    setStopping(true)
                    void call('cancel').catch(() => setStopping(false))
                  }}
                >
                  处理完当前文件后停止
                </button>
              </div>
            ) : (
              <strong>{busy}</strong>
            )}
            {busy.match(/只读|识别|检查目录本层|核验 GLM/) && (
              <button className="plain" onClick={() => call('cancel')}>
                取消
              </button>
            )}
          </div>
        </div>
      )}
      {toast && (
        <div className="toast" role="status">
          <i />
          {toast}
          <IconBtn icon={X} size={14} label="关闭提示" onClick={() => say('')} />
        </div>
      )}
      {dialog?.kind === 'error' && (
        <Overlay title="暂时无法完成" close={() => show(null)}>
          <p className="dialog-copy">{dialog.message}</p>
          <div className="actions">
            <button className="primary" onClick={() => show(null)}>
              知道了
            </button>
          </div>
        </Overlay>
      )}
      {dialog?.kind === 'report' && (
        <Overlay title={'已' + dialog.action + ' ' + dialog.report.done + ' 项'} close={() => show(null)}>
          {dialog.report.stopped > 0 && (
            <p className="dialog-copy stop-copy">
              已按你的要求停止。还有 {dialog.report.stopped} 项尚未处理，文件仍在操作前的位置。
            </p>
          )}
          {!!dialog.report.issues.length && (
            <>
              <p className="dialog-copy">{dialog.report.issues.length} 项需要复核。请检查原位置与去向。</p>
              <ul className="issues">
                {dialog.report.issues.map((e, i) => (
                  <li key={i}>{e}</li>
                ))}
              </ul>
            </>
          )}
          <div className="actions">
            <button
              className="secondary"
              onClick={() => {
                show(null)
                history()
              }}
            >
              查看历史
            </button>
            <button className="primary" onClick={() => show(null)}>
              知道了
            </button>
          </div>
        </Overlay>
      )}
      {dialog?.kind === 'commit' && (
        <Overlay
          title={dialog.dir ? '整体移动这个文件夹？' : '归档所选的 ' + dialog.ids.length + ' 项？'}
          close={() => show(null)}
        >
          <p className="dialog-copy">
            {dialog.dir
              ? '将保留文件夹原名和内部相对路径，不会合并目录。'
              : '文件会在磁盘上实际移动。执行前再次核对来源与目标，已存在的文件不会被覆盖。'}
          </p>
          {common?.to && (
            <div className="batch-summary">
              <strong>
                {common.group} · {dialog.rows.length} 项
              </strong>
              <span title={dirname(common.to)}>
                {readable(dirname(common.from), s)} → {readable(dirname(common.to), s)}
              </span>
            </div>
          )}
          <BatchList
            s={s}
            label="归档"
            plan={dialog}
            task={task}
            proceed={(disabled) => (
              <div className="actions">
                <button className="secondary" onClick={() => show(null)}>
                  取消
                </button>
                <button className="primary" disabled={disabled} onClick={apply}>
                  确认移动
                  <ArrowRight size={16} />
                </button>
              </div>
            )}
          />
        </Overlay>
      )}
      {dialog?.kind === 'undo' && (
        <Overlay title={'撤销 ' + dialog.ids.length + ' 项归档？'} close={() => show(null)}>
          <p className="dialog-copy">
            逐项恢复到原名、原位置。已编辑、被替换或原名被占用的文件会留在原位，并列出原因。恢复的文件不会再次被自动送走。
          </p>
          <BatchList
            s={s}
            label="撤销"
            plan={dialog}
            task={task}
            proceed={(disabled) => (
              <div className="actions">
                <button className="secondary" onClick={() => show(null)}>
                  取消
                </button>
                <button className="primary" disabled={disabled} onClick={apply}>
                  <Undo2 size={16} />
                  确认撤销
                </button>
              </div>
            )}
          />
        </Overlay>
      )}
    </div>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
