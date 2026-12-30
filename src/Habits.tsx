import { useState } from 'react'
import { History, ChevronRight, Undo2 } from 'lucide-react'
import { Overlay, type AppProps } from './ui'
import { call, readable, type Config } from './api'

type Pattern = {
  id: string
  project: string
  source: string
  extension: string
  target: string
  count: number
  split: boolean
  style: Config['reportStyle'] | null
}

export function Habits({ s, task, refresh }: Pick<AppProps, 's' | 'task' | 'refresh'>) {
  const [items, set] = useState<Pattern[] | null>(null)
  const [about, forget] = useState('')
  const [query, search] = useState('')
  const load = () => call<Pattern[]>('habits')
  const reset = (id: string) =>
    task(
      '',
      async () => {
        await call('forget_habit', { id })
        await refresh()
        return load()
      },
      (r) => {
        set(r)
        forget('')
        search('')
      },
    )
  const shown =
    items?.filter((i) =>
      [i.project, i.source, i.target, i.extension]
        .join(' ')
        .toLowerCase()
        .includes(query.trim().toLowerCase()),
    ) ?? []
  const styles = { adaptive: '', year: '年份在前', company: '公司在前', short: '简短年报名称' }
  const enabled = s.config.useHistory && s.config.mode !== 'rules'
  return (
    <>
      <button
        className="secondary"
        onClick={() =>
          task('正在读取本机整理记录', load, (r) => {
            forget('')
            search('')
            set(r)
          })
        }
      >
        查看习惯
      </button>
      {items && (
        <Overlay wide title="从你的选择中学到的习惯" close={() => set(null)}>
          <p className="dialog-copy">
            {enabled
              ? '只参考你亲自确认、尚未撤销的归档。每次仍需确认，习惯不会自动移动文件。'
              : '当前未启用习惯建议。这里列出历史记录中的重复选择。'}
          </p>
          {items.length > 6 && (
            <label className="field">
              <input
                type="search"
                placeholder="按项目、来源或格式筛选"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
            </label>
          )}
          <div className="habit-view">
            {!items.length && (
              <div className="habit-empty">
                <History size={25} />
                <strong>还没有可参考的习惯</strong>
                <p>同一来源、项目和格式有两份手动归档后，会在这里显示。</p>
              </div>
            )}
            {!!items.length && !shown.length && <p className="summary-facts">没有匹配的习惯</p>}
            {shown.map((h) => (
              <div className="habit" key={h.id}>
                <div className="habit-head">
                  <strong>{h.project}</strong>
                  <span>
                    {h.extension.toUpperCase()} · {h.count} 份
                  </span>
                  <span className="grow" />
                  {about !== h.id && (
                    <button className="plain" onClick={() => forget(h.id)}>
                      忘记这条
                    </button>
                  )}
                </div>
                <p title={h.source + ' → ' + h.target}>
                  {readable(h.source, s)} <ChevronRight size={14} />{' '}
                  {h.split ? '去向不一致，暂不建议' : readable(h.target, s)}
                </p>
                {h.style && !h.split && <small>命名习惯 · {styles[h.style]}</small>}
                {about === h.id && (
                  <div className="habit-action">
                    <p>以后的建议将忽略这条习惯已有的记录。历史和撤销仍可用，新选择可以形成新习惯。</p>
                    <button className="plain" onClick={() => forget('')}>
                      取消
                    </button>
                    <button className="primary" onClick={() => reset(h.id)}>
                      <Undo2 size={14} />
                      确认忘记
                    </button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </Overlay>
      )}
    </>
  )
}
