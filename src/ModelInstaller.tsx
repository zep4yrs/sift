import { useEffect, useRef, useState } from 'react'
import {
  ArrowUpRight,
  Check,
  Download,
  FileArchive,
  FolderOpen,
  Pause,
  RefreshCw,
  ScanText,
  ShieldCheck,
  X,
} from 'lucide-react'
import { Overlay } from './ui'
import { call } from './api'
import './model-installer.css'

type Mirror = 'auto' | 'cnb' | 'github'
type Source = Mirror | 'local' | 'folder' | 'current'
type Job = {
  busy: boolean
  phase: string
  source: string
  bytes: number
  total: number
  cached: number
  message: string
}

const mirrors: [Mirror, string][] = [
  ['auto', '自动选择'],
  ['cnb', 'CNB'],
  ['github', 'GitHub'],
]
const links = [
  ['upstream', '官方源码'],
  ['weights', '原始权重'],
  ['quantized', 'Q8 权重'],
  ['runtime', 'llama.cpp'],
  ['sift', '拾序推理程序'],
]
const stages: Record<string, string> = {
  starting: '正在准备安装',
  connecting: '正在连接',
  download: '正在下载',
  hash: '正在校验压缩包',
  unpack: '正在解压',
  verify: '正在核对模型和程序',
  stopping: '正在停止',
  paused: '安装已暂停',
  error: '安装未完成',
}
const size = (n: number) =>
  n >= 1e9 ? (n / 1e9).toFixed(2) + ' GB' : (n / 1e6).toFixed(n < 1e7 ? 1 : 0) + ' MB'
const ratio = (n: number, d: number) => (d > 0 ? Math.min(100, Math.floor((n * 100) / d)) : 0)

function ModelRing({ busy, ready, progress }: { busy: boolean; ready: boolean; progress: number }) {
  return (
    <div className={'model-ring' + (busy ? ' is-busy' : '') + (ready ? ' is-ready' : '')} aria-hidden>
      <svg viewBox="0 0 92 92" width="92" height="92">
        <circle cx="46" cy="46" r="37" fill="none" stroke="#e6ebff" strokeWidth="6" />
        {busy && progress > 0 ? (
          <circle
            cx="46"
            cy="46"
            r="37"
            fill="none"
            stroke="#174bff"
            strokeWidth="6"
            strokeLinecap="round"
            pathLength="100"
            strokeDasharray={progress + ' 100'}
            transform="rotate(-90 46 46)"
          />
        ) : (
          <g className="model-orbit" fill="none" strokeWidth="6" strokeLinecap="round">
            {[
              [0, 39, '#2452ff'],
              [43, 17, '#2fb59b'],
              [64, 24, '#718fff'],
              [92, 4, '#ff7550'],
            ].map(([start, len, tint]) => (
              <circle
                key={start}
                cx="46"
                cy="46"
                r="37"
                pathLength="100"
                stroke={String(tint)}
                strokeDasharray={len + ' 100'}
                transform={'rotate(' + (Number(start) * 3.6 - 81) + ' 46 46)'}
              />
            ))}
          </g>
        )}
      </svg>
      {busy && progress > 0 ? <b>{progress}%</b> : ready ? <Check size={27} /> : <ScanText size={27} />}
    </div>
  )
}

export function ModelInstaller({
  installed,
  close,
  notify,
}: {
  installed: boolean
  close: () => void
  notify: (v: string) => void
}) {
  const [job, setJob] = useState<Job>()
  const [mirror, setMirror] = useState<Mirror>('auto')
  const [requesting, setRequesting] = useState(false)
  const [error, setError] = useState('')
  const opened = useRef(true)
  const timer = useRef<number | undefined>(undefined)
  const sequence = useRef(0)
  const update = async () => {
    clearTimeout(timer.current)
    const token = ++sequence.current
    try {
      const state = await call<Job>('vision_progress')
      if (!opened.current || token !== sequence.current) return
      setJob(state)
      if (state.busy) timer.current = window.setTimeout(update, 350)
    } catch (e) {
      if (opened.current) setError(String(e))
    }
  }
  useEffect(() => {
    opened.current = true
    void update()
    return () => {
      opened.current = false
      clearTimeout(timer.current)
    }
  }, [])
  const install = async (source: Source) => {
    if (requesting || job?.busy) return
    setRequesting(true)
    setError('')
    const operation = call<boolean>('install_vision', { source })
    // A native file picker can stay open indefinitely. Poll while it is open
    // so the first verification step is visible immediately after selection.
    const poll = window.setInterval(() => {
      if (opened.current) void update()
      else clearInterval(poll)
    }, 450)
    try {
      const ok = await operation
      if (ok && !opened.current) notify('GLM-OCR 已就绪，可在文件详情中复核标题')
    } catch (e) {
      if (opened.current) setError(String(e))
      else notify('GLM-OCR 安装未完成，可在设置中查看原因')
    } finally {
      clearInterval(poll)
      if (opened.current) {
        setRequesting(false)
        void update()
      }
    }
  }
  const control = async (op: string) => {
    setError('')
    try {
      await call(op)
      await update()
    } catch (e) {
      setError(String(e))
    }
  }
  const linkTo = async (link: string) => {
    try {
      await call('vision_link', { link })
    } catch (e) {
      setError(String(e))
    }
  }
  const busy = !!job?.busy
  const locked = busy || requesting
  const ready = installed
  const phase = job?.phase || 'idle'
  const cached = job?.cached || 0
  const progress = job ? ratio(job.bytes, job.total) : 0
  const ongoing = busy && ['download', 'unpack', 'hash'].includes(phase)
  const failed = error || (phase === 'error' ? job?.message : '')
  return (
    <Overlay title="GLM-OCR 标题复核" close={close}>
      <div className="model-panel">
        <div className="model-banner">
          <ModelRing busy={busy} ready={ready} progress={ongoing ? progress : 0} />
          <div>
            <div className="model-kicker">
              GLM-OCR <i /> Q8 <i /> CPU
            </div>
            <h3 aria-live="polite">
              {busy
                ? stages[phase]
                : failed
                  ? '安装未完成'
                  : ready
                    ? '本机增强包已就绪'
                    : phase === 'paused'
                      ? '安装已暂停'
                      : '看清扫描件上的标题'}
            </h3>
            <p>
              {busy
                ? [job?.source, ongoing ? size(job!.bytes) + ' / ' + size(job!.total) : '可关闭窗口继续处理']
                    .filter(Boolean)
                    .join(' · ')
                : ready
                  ? '打开 PDF 或图片详情，点击「GLM-OCR 复核」。'
                  : '按需重读图片或 PDF 首页上部，标题由你确认。'}
            </p>
          </div>
        </div>
        {busy && (
          <div className="model-activity">
            {ongoing && <progress aria-label={stages[phase]} value={progress} max="100" />}
            <div>
              <span>{phase === 'download' ? '暂停后可断点续传' : '仅在完整校验通过后启用'}</span>
              <button
                className="secondary"
                disabled={phase === 'stopping'}
                onClick={() => void control('pause_vision')}
              >
                {phase === 'download' ? <Pause size={15} /> : <X size={15} />}
                {phase === 'download' ? '暂停下载' : '停止安装'}
              </button>
            </div>
            <p>可以关闭此窗口。安装会在拾序运行期间继续。</p>
          </div>
        )}
        {!busy && (
          <>
            {failed && (
              <div className="model-error" role="alert">
                {failed}
              </div>
            )}
            {!ready && (
              <>
                <div className="model-subhead">
                  <strong>下载来源</strong>
                  <small>1.38 GB · 安装时预留 3 GB</small>
                </div>
                <div className="model-mirrors" role="group" aria-label="下载来源">
                  {mirrors.map(([key, label]) => (
                    <button
                      key={key}
                      disabled={locked}
                      aria-pressed={mirror === key}
                      onClick={() => setMirror(key)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <p className="model-note">
                  {mirror === 'auto'
                    ? '优先使用 CNB，连接失败时切换到 GitHub。'
                    : '只从 ' + (mirror === 'cnb' ? 'CNB' : 'GitHub') + ' 的拾序发行页下载。'}
                  仅在点击安装后联网。
                </p>
                {cached > 0 && (
                  <div className="model-cached">
                    <span>已缓存 {size(cached)}</span>
                    <button disabled={locked} onClick={() => void control('clear_vision_cache')}>
                      清除下载缓存
                    </button>
                  </div>
                )}
                <button
                  className="primary model-get"
                  disabled={locked || !job}
                  onClick={() => void install(mirror)}
                >
                  {cached > 0 ? <RefreshCw size={16} /> : <Download size={17} />}
                  {requesting
                    ? '准备安装…'
                    : cached >= 1379169660
                      ? '继续校验并安装'
                      : cached
                        ? '继续下载并安装'
                        : '下载并安装'}
                </button>
              </>
            )}
            {ready && (
              <div className="model-ready">
                <div className="model-confirm">
                  <ShieldCheck size={18} />
                  {phase === 'ready' && job?.source === '当前增强包'
                    ? '已确认模型权重与推理程序完整。'
                    : '每次使用前重新校验，复核建议需手动确认。'}
                </div>
                <div className="model-manage">
                  <button disabled={locked} onClick={() => void control('open_vision_folder')}>
                    打开模型目录 <ArrowUpRight size={13} />
                  </button>
                  <button disabled={locked} onClick={() => void install('current')}>
                    检查完整性
                  </button>
                  {cached > 0 && (
                    <button disabled={locked} onClick={() => void control('clear_vision_cache')}>
                      清除下载缓存
                    </button>
                  )}
                </div>
              </div>
            )}
            <div className="model-import">
              {!ready && (
                <button className="secondary" disabled={locked} onClick={() => void install('local')}>
                  <FileArchive size={16} />
                  导入本地 ZIP
                </button>
              )}
              <button className="secondary" disabled={locked} onClick={() => void install('folder')}>
                <FolderOpen size={16} />
                {ready ? '切换本地目录' : '选择已有目录'}
              </button>
              {ready && (
                <button className="primary" onClick={close}>
                  完成
                </button>
              )}
            </div>
          </>
        )}
        <div className="model-source">
          <p>
            <ShieldCheck size={16} />
            文件留在本机，仅在你点击复核时加载模型。
          </p>
          <div>
            {links.map(([id, title]) => (
              <button key={id} onClick={() => void linkTo(id)}>
                {title}
                <ArrowUpRight size={12} />
              </button>
            ))}
          </div>
        </div>
      </div>
    </Overlay>
  )
}
