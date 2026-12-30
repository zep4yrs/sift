import { useMemo, useState } from 'react'
import { Steps } from './Batch'
import { ArrowRight, FolderOpen, Overlay, X, type AppProps } from './ui'
import { CopyCheck, Library, ScanSearch } from 'lucide-react'
import { batchKey, bytes, call, dirname, readable, type Item, type Scan } from './api'

type Result = { checked: number; skipped: number; bytes: number; groups: string[][] }
type Props = Pick<AppProps, 's' | 'task'> & {
  scan: Scan
  matches: Item[]
  existingOnly: boolean
  onConfirm: (rows: Item[]) => void
}
export function ReviewTools({ s, task, scan, matches, existingOnly, onConfirm }: Props) {
  const [dialog, open] = useState<'copies' | 'folders' | null>(null)
  const [result, report] = useState<Result>()
  const [filter, setFilter] = useState('')
  const [page, setPage] = useState(0)
  const items = useMemo(() => new Map(scan.items.map((item) => [item.id, item])), [scan.items])
  const existing = useMemo(() => {
    const groups = new Map<string, Item[]>()
    for (const i of matches) {
      if (!i.existing || i.state !== 'conflict' || !i.to || i.insight.conflict || i.insight.uncertain)
        continue
      const key = batchKey(i)
      if (!key) continue
      const group = groups.get(key) ?? []
      group.push(i)
      groups.set(key, group)
    }
    return [...groups.values()].sort((a, b) => b.length - a.length)
  }, [matches])
  const compare = () => {
    open(null)
    return task(
      '正在只读比对候选文件',
      () => call<Result>('compare_copies', { token: scan.token }),
      (r) => {
        report(r)
        open('copies')
      },
    )
  }
  const confirm = async (group: Item[]) => {
    open(null)
    await task(
      '正在只读检查这组文件',
      () => call<Item[]>('confirm_existing', { ids: group.map((i) => i.id) }),
      onConfirm,
    )
  }
  const groups = useMemo(
    () =>
      result?.groups
        .map((ids) => ids.map((id) => items.get(id)).filter((i): i is Item => !!i))
        .filter(
          (rows) =>
            rows.length > 1 && rows.some((i) => i.name.toLowerCase().includes(filter.trim().toLowerCase())),
        ) ?? [],
    [items, result, filter],
  )
  const total = existingOnly ? existing.length : groups.length
  const current = Math.max(0, Math.min(page, Math.ceil(total / 12) - 1))
  const navigation = <Steps total={total} size={12} page={current} move={setPage} />
  if (existingOnly)
    return existing.length ? (
      <>
        <button
          className="plain review-join"
          title={'有 ' + existing.length + ' 组匹配已有目录'}
          onClick={() => {
            setPage(0)
            open('folders')
          }}
        >
          <FolderOpen size={16} />
          核对已有目录
        </button>
        {dialog === 'folders' && (
          <Overlay title="沿用已有目录" close={() => open(null)}>
            <p className="dialog-copy">
              在已选接收位置找到了同名目录。确认只针对这一批，下次自动移动仍需另设样例。
            </p>
            {navigation}
            <div className="existing-list" key={current}>
              {existing.slice(current * 12, current * 12 + 12).map((group) => (
                <section className="folder-group" key={batchKey(group[0])}>
                  <strong>
                    <Library size={18} />
                    {group[0].group}
                  </strong>
                  <p>
                    {readable(dirname(group[0].from), s)} → {readable(dirname(group[0].to!), s)}
                  </p>
                  <small>
                    {group
                      .slice(0, 3)
                      .map((i) => i.name)
                      .join('、')}
                    {group.length > 3 ? ' 等 ' + group.length + ' 份' : ''}
                  </small>
                  <button className="secondary" onClick={() => confirm(group)}>
                    检查这 {group.length} 份的去向 <ArrowRight size={15} />
                  </button>
                </section>
              ))}
            </div>
          </Overlay>
        )}
      </>
    ) : null
  return (
    <>
      <button
        className="plain compare-link"
        title="在本机核对重复内容"
        aria-label="核对重复文件"
        onClick={() => {
          report(undefined)
          setFilter('')
          setPage(0)
          open('copies')
        }}
      >
        <CopyCheck size={17} />
        <span>核对重复</span>
      </button>
      {dialog === 'copies' && (
        <Overlay title="核对重复文件" close={() => open(null)}>
          {!result ? (
            <>
              <p className="dialog-copy">
                只在本机读取这次存量预览中同来源、同格式、同大小的候选文件。按完整内容比对，不解压、不执行、不移动。
              </p>
              <div className="compare-hint">
                <ScanSearch size={22} />
                <div>
                  <strong>重名不代表重复</strong>
                  <p>
                    本次最多读取 2
                    GiB。跳过文件夹、保护项、正在写入和保留原位的文件。结果只供核对，不会自动删除。
                  </p>
                </div>
              </div>
              <div className="actions">
                <button className="secondary" onClick={() => open(null)}>
                  取消
                </button>
                <button className="primary" onClick={compare}>
                  开始只读比对 <ArrowRight size={16} />
                </button>
              </div>
            </>
          ) : (
            <>
              <p className="dialog-copy">
                比对了 {result.checked} 份候选文件，共读取 {bytes(result.bytes)}。找到 {result.groups.length}{' '}
                组内容相同的文件。
                {result.skipped > 0
                  ? '另有 ' + result.skipped + ' 份超出预算、被占用或已改变，未能核对。'
                  : ''}
              </p>
              {(result.groups.length > 3 || result.groups.some((g) => g.length > 20)) && (
                <label className="field">
                  <input
                    type="search"
                    value={filter}
                    onChange={(e) => {
                      setFilter(e.target.value)
                      setPage(0)
                    }}
                    placeholder="按文件名筛选重复组"
                  />
                </label>
              )}
              {navigation}
              <div className="duplicate-scroll" key={current + ':' + filter}>
                {!groups.length && !!filter && <p className="dialog-copy">没有匹配的文件名</p>}
                {groups.slice(current * 12, current * 12 + 12).map((rows) => (
                  <section className="duplicate-block" key={rows[0].id}>
                    <strong>
                      {readable(dirname(rows[0].from), s)} · {rows.length} 份 · 每份 {bytes(rows[0].size)}
                    </strong>
                    {rows.map((i) => (
                      <div key={i.id} className="duplicate-file">
                        <strong title={i.from}>{i.name}</strong>
                        <button
                          className="plain accent"
                          onClick={() => task('', () => call('locate', { id: i.id, history: false }))}
                        >
                          <FolderOpen size={15} />
                          定位
                        </button>
                      </div>
                    ))}
                  </section>
                ))}
              </div>
              <div className="actions">
                <span className="hint grow">仅供核对，所有原件均已保留</span>
                <button className="secondary" onClick={() => open(null)}>
                  <X size={15} />
                  关闭
                </button>
              </div>
            </>
          )}
        </Overlay>
      )}
    </>
  )
}
