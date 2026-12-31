import { useState } from 'react'
import { ModelInstaller } from './ModelInstaller'
import { Habits } from './Habits'
import { version } from '../package.json'
import {
  ArrowLeft,
  Overlay,
  ArrowUpRight,
  IconBtn,
  KindIcon,
  Pause,
  Play,
  ShieldCheck,
  Switch,
  Trash2,
  labels,
  type AppProps,
} from './ui'
import { call, errText, modeNames, readable, type Config } from './api'
import {
  ChevronRight,
  Compass,
  FolderOpen,
  LogOut,
  MonitorCog,
  Plus,
  Power,
  SlidersHorizontal,
  FolderLock,
  FolderTree,
  Settings2,
  Files,
  ScanText,
} from 'lucide-react'

export function Prefs({
  s,
  go,
  setup,
  task,
  refresh,
  notify,
  leave,
  initialTab,
}: {
  setup: (step?: number, config?: Config) => void
  leave: () => void
  initialTab?: string
} & AppProps) {
  const [tab, change] = useState<'main' | 'paths' | 'protection' | 'misc'>(
    initialTab === 'paths' || initialTab === 'protection' || initialTab === 'misc' ? initialTab : 'main',
  )
  const auto = s.autoSort
  const [notices, showNotices] = useState('')
  const [confirmClear, setConfirmClear] = useState(false)
  const c = s.config
  const [installModel, showModel] = useState(false)
  const pause = () =>
    task('', async () => {
      try {
        await call('pause', { paused: !s.paused })
        await refresh()
      } catch (e) {
        await refresh().catch(() => {})
        notify(errText(e))
      }
    })
  const startup = (enabled: boolean) =>
    task(
      '',
      async () => {
        await call('auto_start', { enabled })
        await refresh()
      },
      () => notify(enabled ? '已开启登录后自动启动' : '已关闭登录后自动启动'),
    )
  const set = (key: 'tray' | 'reduceMotion', v: boolean) =>
    task('', async () => {
      await call('preference', { key, value: v })
      await refresh()
    })
  const add = () =>
    task('', async () => {
      const dir = await call<string | null>('pick')
      if (dir) setup(5, { ...c, excluded: [...new Set([...c.excluded, dir])] })
    })
  const open = (path: string) => task('', () => call('open_place', { path }))
  const reopenGuide = () =>
    task(
      '',
      async () => {
        await call('guide', { action: 'reopen' })
        await refresh()
      },
      () => {
        go('home')
        notify('已重新打开新手引导，不会改动授权与归档历史')
      },
    )
  const guideStatus =
    s.guide.status === 'completed'
      ? '已完成'
      : s.guide.status === 'skipped'
        ? '已跳过'
        : s.guide.legacy
          ? '升级档案默认不弹出'
          : s.guide.dismissed
            ? '已关闭'
            : '未开始'
  return (
    <section className="workspace">
      <div className="page-shell settings-shell">
        <div className="files-title">
          <IconBtn icon={ArrowLeft} label="返回圆环" onClick={() => go('home')} />
          <h1>设置</h1>
          <span className="grow" />
          <button className="secondary" onClick={() => setup(0)}>
            <SlidersHorizontal size={16} />
            调整整理方式
          </button>
        </div>
        <div className="filterbar prefs-tabs">
          {(
            [
              ['main', '自动整理'],
              ['paths', '位置与去向'],
              ['protection', '目录保护'],
              ['misc', '偏好'],
            ] as const
          ).map(([id, title]) => (
            <button key={id} onClick={() => change(id)} className={tab === id ? 'selected' : ''}>
              {title}
            </button>
          ))}
        </div>
        <div className="pane-scroll prefs-body" key={tab}>
          {s.notices.length > 0 && (
            <div className="alerts">
              {s.notices.map((n, i) => (
                <p key={i}>{n}</p>
              ))}
              <button
                className="plain"
                onClick={() =>
                  task('', async () => {
                    await call('clear_notices')
                    await refresh()
                  })
                }
              >
                知道了
              </button>
            </div>
          )}
          {tab === 'main' && (
            <>
              {auto && (
                <div className="auto-summary">
                  <div className="section-label">哪些文件允许自动整理</div>
                  <p className="auto-scope-summary">{auto.scope.summary}</p>
                  {auto.halt && (
                    <p className="auto-halt">
                      停止原因：{auto.halt.reason}
                    </p>
                  )}
                  {auto.scope.sources.map((src) => (
                    <div className="auto-source-row" key={src.path}>
                      <i className={'led ' + (!src.watching ? 'disabled' : '')} />
                      <strong>{src.name}</strong>
                      <span>{src.watching ? '正在监听' : src.reason || '未监听'}</span>
                    </div>
                  ))}
                  <p className="small-note">
                    自动移动：
                    {auto.scope.autoKinds.length
                      ? auto.scope.autoKinds.map((k) => labels[k]).join('、')
                      : '没有开启的类型'}
                    {auto.scope.topics.length ? ` · ${auto.scope.topics.length} 条归组样例` : ''} ·
                    下载完成后等待 {auto.scope.graceSecs} 秒并复查文件、目标和权限。
                  </p>
                </div>
              )}
              <div className="switch-line">
                <div>
                  <strong>{s.paused ? '后台整理已暂停' : '已启用 · ' + modeNames[c.mode]}</strong>
                  <p>
                    监听 {c.sources.length} 个来源，下载完成后等待{' '}
                    {c.graceSecs < 60 ? c.graceSecs + ' 秒' : c.graceSecs / 60 + ' 分钟'}
                    。用户移回的文件不会被重复处理。
                  </p>
                </div>
                <button className="secondary" onClick={pause}>
                  {s.paused ? <Play size={16} /> : <Pause size={16} />}
                  {s.paused ? '恢复' : '暂停'}
                </button>
              </div>
              <button className="setting-row" onClick={() => setup(2)}>
                <Settings2 />
                <span className="info-lines">
                  <strong>自动程度与等待时间</strong>
                  <small>{modeNames[c.mode]} · 限制适用类型和新文件处理时机</small>
                </span>
                <ChevronRight />
              </button>
              {confirmClear && (
                <Overlay title="清除本机标题索引？" close={() => setConfirmClear(false)}>
                  <p className="dialog-copy">
                    停止后台识别并清除已缓存的标题。原件、归档历史和归组样例会保留。已打开的预览可以重新扫描。
                  </p>
                  <div className="actions">
                    <button className="secondary" onClick={() => setConfirmClear(false)}>
                      取消
                    </button>
                    <button
                      className="primary"
                      onClick={() =>
                        task('正在清除标题索引', async () => {
                          await call('index_control', { action: 'clear' })
                          await refresh()
                          setConfirmClear(false)
                          notify('本机标题索引已清除')
                        })
                      }
                    >
                      确认清除
                    </button>
                  </div>
                </Overlay>
              )}
              <button className="setting-row" onClick={() => setup(3)}>
                <ScanText />
                <span className="info-lines">
                  <strong>本机识别与标题命名</strong>
                  <small>
                    {c.readContent && c.mode !== 'rules'
                      ? (s.paddle ? 'PP-OCRv6 · ' : '') +
                        'Windows OCR ' +
                        (s.ocr.join(' / ') || '不可用') +
                        (s.semantic ? (s.semanticError ? ' · 语义模型暂不可用' : ' · BGE 中文语义') : '') +
                        ' · ' +
                        (c.smartNames ? '可建议新名' : '保留原名')
                      : '只根据文件名与格式判断'}
                  </small>
                </span>
                <ChevronRight />
              </button>
              <div className="setting-row">
                <FolderTree />
                <span className="info-lines">
                  <strong>个人习惯与本机索引</strong>
                  <small>
                    {c.useHistory && c.mode !== 'rules' ? '参考手动归档历史' : '未参考历史'} ·{' '}
                    {c.keepIndex && c.readContent && c.mode !== 'rules'
                      ? '已索引 ' +
                        (s.indexing.saved + s.entries.filter((e) => e.heading || e.tone).length) +
                        ' 份资料'
                      : '标题仅在本次运行中使用'}
                  </small>
                </span>
                <Habits s={s} task={task} refresh={refresh} />
                <button className="secondary" onClick={() => setConfirmClear(true)}>
                  清除索引
                </button>
              </div>
              <button className="setting-row" onClick={() => showModel(true)}>
                <ScanText />
                <span className="info-lines">
                  <strong>GLM-OCR 标题复核 · {s.vision ? '已就绪' : '安装增强包'}</strong>
                  <small>
                    {s.vision
                      ? '在 PDF 或图片详情里按需复核。点击管理模型和来源。'
                      : '在拾序内下载并校验，也可导入本地 ZIP。约 1.38 GB，仅在复核时加载。'}
                  </small>
                </span>
                <ChevronRight />
              </button>
              {installModel && (
                <ModelInstaller installed={s.vision} close={() => showModel(false)} notify={notify} />
              )}
              <button className="setting-row" onClick={() => setup(4)}>
                <FolderTree />
                <span className="info-lines">
                  <strong>
                    归组样例 · {c.mode === 'rules' ? 0 : c.topics.filter((t) => t.enabled).length} 条生效
                  </strong>
                  <small>编辑主题词、扩展名、排除词和接收目录</small>
                </span>
                <ChevronRight />
              </button>
              {c.topics.map((t, i) => (
                <button className="topic-overview" key={i} onClick={() => setup(4)}>
                  <i className={'led ' + (!t.enabled ? 'disabled' : '')} />
                  <strong>{t.anchor}</strong>
                  <span>
                    {readable(t.root, s)} / {t.folder}
                  </span>
                  <ChevronRight size={16} />
                </button>
              ))}
            </>
          )}
          {tab === 'paths' && (
            <>
              <div className="section-label">
                接收来源
                <button className="plain accent" onClick={() => setup(0)}>
                  编辑
                </button>
              </div>
              {c.sources.map((p) => (
                <button key={p} className="setting-row" onClick={() => open(p)}>
                  <FolderOpen />
                  <span className="info-lines">
                    <strong>{readable(p, s)}</strong>
                    <small>{p} · 仅本层</small>
                  </span>
                  <ArrowUpRight />
                </button>
              ))}
              <div className="section-label">
                归档去向
                <button className="plain accent" onClick={() => setup(1)}>
                  编辑
                </button>
              </div>
              {c.routes.map((r) => (
                <button
                  key={r.kind}
                  className="topic-overview"
                  onClick={() => (r.enabled ? open(r.root) : setup(1))}
                >
                  <KindIcon kind={r.kind} size={19} />
                  <strong>{labels[r.kind]}</strong>
                  <span>{r.enabled ? readable(r.root, s) + ' / ' + r.folder : '未启用'}</span>
                  <small>{r.enabled ? (r.auto && c.mode !== 'preview' ? '类型自动' : '需核对') : ''}</small>
                  <ChevronRight size={16} />
                </button>
              ))}
              {!s.lab && (
                <button className="setting-row" onClick={() => task('', () => call('recycle'))}>
                  <Trash2 />
                  <span className="info-lines">
                    <strong>打开系统回收站</strong>
                    <small>由 Windows 管理，拾序 · Sift 不会扫描或清空回收站。</small>
                  </span>
                  <ArrowUpRight />
                </button>
              )}
            </>
          )}
          {tab === 'protection' && (
            <>
              <div className="setting-row">
                <ShieldCheck />
                <span className="info-lines">
                  <strong>已保护的范围</strong>
                  <small>
                    工程、隐藏项、联接、占位文件与未知文件夹默认保留。系统不自动删除或覆盖同名文件。
                  </small>
                </span>
              </div>
              <div className="section-label">
                额外排除的目录
                <button className="plain accent" onClick={add}>
                  <Plus size={16} />
                  另选目录
                </button>
              </div>
              {c.excluded.length ? (
                c.excluded.map((p) => (
                  <div className="topic-overview" key={p}>
                    <FolderLock size={18} />
                    <span>{p}</span>
                    <button
                      onClick={() => setup(5, { ...c, excluded: c.excluded.filter((v) => v !== p) })}
                      className="plain"
                    >
                      移除
                    </button>
                  </div>
                ))
              ) : (
                <p className="small-note">
                  尚未额外排除目录。添加后，该目录及其子目录不会成为归档来源或目标。
                </p>
              )}
              <button className="setting-row" onClick={() => go('review')}>
                <Files />
                <span className="info-lines">
                  <strong>查看文件级例外</strong>
                  <small>在存量预览中选择「保留原位」，可重新允许单个文件参与整理。</small>
                </span>
                <ArrowUpRight />
              </button>
            </>
          )}
          {tab === 'misc' && (
            <>
              {!s.lab && (
                <div className="switch-line">
                  <div>
                    <strong>登录时启动</strong>
                    <p>启用后跟随当前 Windows 用户登录启动。</p>
                  </div>
                  <Switch label="登录时启动" on={s.autoStart} toggle={startup} />
                </div>
              )}
              <div className="switch-line">
                <div>
                  <strong>关闭窗口时保留在托盘</strong>
                  <p>主窗口隐藏后，已授权的后台整理继续工作。</p>
                </div>
                <Switch label="保留在托盘" on={c.tray} toggle={(v) => set('tray', v)} />
              </div>
              <div className="switch-line">
                <div>
                  <strong>减少动态效果</strong>
                  <p>暂停圆环呼吸和界面过渡。也遵循系统减少动画设置。</p>
                </div>
                <Switch label="减少动态效果" on={c.reduceMotion} toggle={(v) => set('reduceMotion', v)} />
              </div>
              <div className="setting-row guide-pref">
                <Compass />
                <span className="info-lines">
                  <strong>新手引导 · {guideStatus}</strong>
                  <small>按现有文件和实际归档记录提示下一步；重新打开不改授权和归档历史。</small>
                </span>
                <button className="secondary" onClick={reopenGuide}>
                  重新打开引导
                </button>
              </div>
              <div className="setting-row">
                <MonitorCog />
                <span className="info-lines">
                  <strong>拾序 · Sift {version} · Windows x64</strong>
                  <small>
                    文件名、路径、样例和操作记录仅保存在此设备。关闭程序后，已归档文件仍留在原生目录。
                  </small>
                </span>
              </div>
              <button
                className="plain accent"
                onClick={() => task('', () => call<string>('notices'), showNotices)}
              >
                开源组件与模型许可
                <ChevronRight size={15} />
              </button>
            </>
          )}
        </div>
        {notices && (
          <Overlay wide title="开源组件与模型许可" close={() => showNotices('')}>
            <pre className="legal-copy">{notices}</pre>
          </Overlay>
        )}
        <div className="bottom-actions">
          <span>{s.lab ? '体验区的资料与个人设置相互独立' : '配置更改需重新试跑后生效'}</span>
          <div className="buttons">
            {s.lab ? (
              <button className="secondary" onClick={leave}>
                <LogOut size={16} />
                退出体验
              </button>
            ) : (
              <button className="plain" onClick={() => call('exit')}>
                <Power size={16} />
                退出 拾序 · Sift
              </button>
            )}
          </div>
        </div>
      </div>
    </section>
  )
}
