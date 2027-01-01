import type { Entry, Item, Kind } from './api'

const parent = (p: string) => p.replace(/[\\/][^\\/]*$/, '')
const leaf = (p: string) => p.split(/[\\/]/).pop() ?? p
const ext = (p: string) =>
  leaf(p)
    .toLowerCase()
    .match(/\.([a-z0-9]+)$/)?.[1] ?? ''
const fold = (v: string) => v.normalize('NFKC').toLowerCase()
const normalize = (s: string) => fold(s).replace(/[\s­_·•—\-()[\]【】（）]+/g, '')

export const needsRecheck = (r: Entry) =>
  r.status === 'conflict' || r.status === 'prepared' || r.status === 'restoring'

export const undoFailed = (r: Entry) => r.status === 'moved' && !!r.undoError
export const needsReview = (r: Entry) => needsRecheck(r) || undoFailed(r)

// A journal entry records a move, not a live directory scan. Only a confirmed
// move or undo provides a candidate path for the kernel's identity check.
export function historyView(r: Entry) {
  const original = leaf(r.source)
  const archived = leaf(r.destination)
  const renamed = original !== archived
  if (r.status === 'moved') {
    const failed = undoFailed(r)
    return {
      name: archived,
      secondary: failed ? r.undoError : renamed ? '原名 ' + original : r.group,
      location: r.destination,
      time: failed ? (r.undoFailedAt ?? r.time) : r.time,
      label: failed ? '已归档 · 撤销未完成' : r.automatic ? '自动归档' : '已归档',
      description: failed
        ? '撤销未完成：' + r.undoError
        : r.automatic
          ? '拾序已自动移到归档位置。可以撤销，放回原处。'
          : '已移到归档位置。可以撤销，放回原处。',
    }
  }
  if (r.status === 'undone')
    return {
      name: original,
      secondary: renamed ? '归档名 ' + archived : r.group,
      location: r.source,
      time: r.reverted ?? r.time,
      label: '已撤销',
      description: '已按原名放回原位置，无需再次撤销。',
    }
  return {
    name: original,
    secondary: renamed ? '归档名 ' + archived : r.group,
    location: null,
    time: r.time,
    label: '需复核',
    description: '原件位置尚未确认。请保留两处文件，核对后再操作。',
  }
}

export const collectionKey = (r: Entry) => {
  const name = r.project || r.group
  return name
    ? JSON.stringify(['subject', fold(parent(r.source)), fold(name)])
    : JSON.stringify(['folder', fold(parent(r.destination))])
}
export type Collection = {
  id: string
  name: string
  source: string
  folders: string[]
  entries: Entry[]
  formats: number
  recent: number
  project: boolean
}
export function collections(entries: Entry[]): Collection[] {
  const map = new Map<string, Entry[]>()
  for (const e of entries) {
    if (e.status !== 'moved') continue
    const id = collectionKey(e),
      rows = map.get(id) ?? []
    rows.push(e)
    map.set(id, rows)
  }
  return Array.from(map, ([id, entries]) => {
    const first = entries[0]
    const folders = [...new Set(entries.map((e) => parent(e.destination)))]
    const label = leaf(folders[0])
    const name =
      first.project ||
      first.group ||
      (['来自下载', '已归档', '收件箱'].includes(label) ? leaf(parent(folders[0])) : label)
    return {
      id,
      name,
      entries,
      source: parent(first.source),
      folders,
      project: !!first.project,
      recent: first.time,
      formats: new Set(entries.map((e) => ext(e.destination)).filter(Boolean)).size,
    }
  }).sort(
    (a, b) =>
      Number(b.project) - Number(a.project) ||
      b.entries.length - a.entries.length ||
      b.recent - a.recent ||
      a.name.localeCompare(b.name, 'zh-CN'),
  )
}

// Version hints are not byte comparisons. Stay in the same source and format
// and strip only explicit copy/revision markers, never an unmarked number.
export function editionKey(e: Entry) {
  if (e.directory) return ''
  const file = leaf(e.destination)
  const base = fold(file.replace(/\.[^./\\]+$/, ''))
    .replace(
      /(?:\s*\(\d{1,4}\)|[ _-]+(?:v\d+(?:\.\d+){0,2}|rev\d+|修订版|修订稿|修订后|更正后|更正版|草稿|初稿|终稿|定稿|最终版|副本|draft|final|copy))+$/gi,
      '',
    )
    .trim()
  if (
    base.length < 3 ||
    /^\d+$/.test(base) ||
    /^(?:img|image|download|附件|未命名|文件|扫描件|文档|截图|照片|微信图片)[ _-]*\d*$/i.test(base)
  )
    return ''
  return JSON.stringify([fold(parent(e.source)), fold(e.project ?? ''), ext(file), base])
}
export function relatedVersions(entries: Entry[], entry: Entry) {
  const key = editionKey(entry)
  return key ? entries.filter((e) => e.id !== entry.id && e.status === 'moved' && editionKey(e) === key) : []
}

export function reviewSummary(items: Item[]) {
  let files = 0,
    singles = 0,
    groups = 0
  const sizes = new Map<string, number>()
  for (const i of items) {
    if (i.directory || ['held', 'protected', 'waiting'].includes(i.state)) continue
    files++
    if (!i.to || !i.group || i.state === 'conflict' || i.insight.uncertain || i.insight.conflict) {
      singles++
      continue
    }
    const id = JSON.stringify([i.group, fold(parent(i.from)), fold(parent(i.to))])
    sizes.set(id, (sizes.get(id) ?? 0) + 1)
  }
  for (const size of sizes.values()) if (size > 1) groups++
  return { files, decisions: singles + sizes.size, groups }
}

type Calendar = { from: number; to: number; label: string }
function calendar(term: string, now: Date): Calendar {
  const y = now.getFullYear(),
    m = now.getMonth(),
    d = now.getDate()
  const day = (n: number) => new Date(y, m, d + n).getTime()
  const month = (n: number) => new Date(y, m + n, 1).getTime()
  const monday = -((now.getDay() + 6) % 7)
  let from = day(0),
    to = day(1)
  const pair = term.match(/^(\d{4})年(\d{1,2})月$/)
  if (pair) {
    from = new Date(+pair[1], +pair[2] - 1, 1).getTime()
    to = new Date(+pair[1], +pair[2], 1).getTime()
  } else if (term === '昨天' || term === '昨日') {
    from = day(-1)
    to = day(0)
  } else if (term === '前天') {
    from = day(-2)
    to = day(-1)
  } else if (['本周', '这周', '这个星期'].includes(term)) {
    from = day(monday)
    to = day(monday + 7)
  } else if (['上周', '上星期', '上个星期'].includes(term)) {
    from = day(monday - 7)
    to = day(monday)
  } else if (['这个月', '本月'].includes(term)) {
    from = month(0)
    to = month(1)
  } else if (['上个月', '上月'].includes(term)) {
    from = month(-1)
    to = month(0)
  } else if (term === '今年') {
    from = new Date(y, 0, 1).getTime()
    to = new Date(y + 1, 0, 1).getTime()
  } else if (term === '去年') {
    from = new Date(y - 1, 0, 1).getTime()
    to = new Date(y, 0, 1).getTime()
  } else if (/^(最近|近)/.test(term)) {
    const n = term.includes('周') ? 7 : term.includes('月') ? 30 : Number(term.match(/\d+/)?.[0] ?? 7)
    from = day(1 - Math.max(1, Math.min(3660, n)))
  }
  return { from, to, label: term + '归档' }
}
const dates =
  /(?:19|20)\d{2}年(?:1[0-2]|0?[1-9])月|今天|今日|昨天|昨日|前天|本周|这周|这个星期|上周|上个?星期|这个月|本月|上个月|上月|今年|去年|(?:最近|近)\s*(?:\d{1,4}\s*天|一周|一个月|7天)/
const typeWords: Record<string, Kind> = {
  图片: 'image',
  照片: 'image',
  图像: 'image',
  视频: 'video',
  影片: 'video',
  音乐: 'music',
  音频: 'music',
  软件: 'software',
  文档: 'document',
}
const exts: Record<string, string[]> = {
  压缩包: ['zip', 'rar', '7z', 'gz', 'tar', 'xz', 'bz2'],
  安装包: ['msi', 'exe', 'msix', 'apk', 'dmg', 'appx', 'pkg'],
  表格: ['xlsx', 'xls', 'csv', 'ods'],
  电子表格: ['xlsx', 'xls', 'csv', 'ods'],
  演示文稿: ['ppt', 'pptx', 'odp'],
  word: ['docx', 'doc', 'odt'],
  excel: ['xls', 'xlsx', 'csv', 'ods'],
  ppt: ['ppt', 'pptx', 'odp'],
}
const cues: Record<string, string[]> = {
  试卷: ['试卷', '试题', '模拟卷'],
  论文: ['论文', '学术期刊', 'paper', 'thesis', 'dissertation'],
  年报: ['年报', '年度报告'],
  合同: ['合同', '协议'],
  发票: ['发票', 'invoice'],
  人工智能: ['人工智能', 'artificialintelligence'],
  会议纪要: ['会议纪要', '会议记录', '会议摘要'],
  简历: ['简历', '履历', 'resume'],
  行程: ['行程', '车票', '机票', '酒店订单', '登机牌', '电子客票'],
}

const places: Record<string, string[]> = {
  下载: ['下载', 'downloads'],
  桌面: ['桌面', 'desktop'],
  文档: ['文档', 'documents'],
  图片: ['图片', 'pictures'],
  视频: ['视频', 'videos'],
  音乐: ['音乐', 'music'],
}
const inPlace = (file: string, place: string) =>
  !place ||
  parent(file)
    .split(/[\\/]/)
    .some((p) => places[place].includes(fold(p)))
type SearchRecord = Pick<
  Entry,
  | 'source'
  | 'destination'
  | 'heading'
  | 'tone'
  | 'size'
  | 'kind'
  | 'directory'
  | 'group'
  | 'reason'
  | 'project'
  | 'note'
>
export function compileQuery(raw: string, now = new Date()) {
  const facets: string[] = [],
    archiveOnly: string[] = []
  let text = fold(raw.trim())
  const required: string[] = [],
    exclude: string[] = []
  text = text.replace(/["“]([^"”]+)["”]/g, (_, term: string) => {
    required.push(term)
    return ' '
  })
  const fileName = text.match(/(?:文件名|原名|名字)(?:包含|含有|是|叫|为)\s*([^\s，,。！？?]+)/)
  if (fileName) {
    required.push(fileName[1])
    text = text.replace(fileName[0], ' ')
    facets.push('名称 ' + fileName[1])
  }
  if (/^[^\s，。,？?]+[.][a-z0-9]{1,7}$/i.test(text)) {
    required.push(text)
    text = ''
  }
  text = text.replace(/(?:不要|排除|不含|去掉|(?:^|\s)-)\s*([^\s，,。！？?]+)/gu, (_, term: string) => {
    exclude.push(term)
    facets.push('不含 ' + term)
    return ' '
  })
  const take = (re: RegExp) => {
    const m = text.match(re)
    if (!m) return ''
    text = text.replace(re, ' ')
    return m[0]
  }
  const archiveFacet = (label: string) => {
    if (label) {
      facets.push(label)
      archiveOnly.push(label)
    }
  }
  const status = take(/撤销未完成|已撤销|已恢复|已还原|已归档|已整理|需复核/)
  const how = take(/自动(?:归档|整理|移动)|手动(?:归档|整理|确认|移动)/)
  const period = take(dates),
    range = period ? calendar(period, now) : null
  const reversed = ['已撤销', '已恢复', '已还原'].includes(status)
  if (range) archiveFacet(reversed ? period + '撤销' : range.label)
  archiveFacet(status)
  archiveFacet(how)
  let from = '',
    into = ''
  text = text.replace(
    /(?:来自|从|来源(?:是|为)?|原来在)\s*(下载|桌面|文档|图片|视频|音乐)(?:文件夹|目录)?(?:来的)?/,
    (_, p: string) => {
      from = p
      facets.push('来自' + p)
      return ' '
    },
  )
  text = text.replace(
    /(?:归档|整理|移|移动|保存|放|分)?(?:到|至|入)\s*(下载|桌面|文档|图片|视频|音乐)(?:文件夹|目录)?/,
    (_, p: string) => {
      into = p
      archiveFacet('归档到' + p)
      return ' '
    },
  )
  const sizes: Array<(n: number) => boolean> = []
  text = text.replace(
    /(?:文件大小|大小)?\s*(大于等于|小于等于|不少于|不超过|不小于|不大于|大于|小于|超过|至少|至多|>=|<=|>|<|≥|≤)\s*(\d{1,10}(?:\.\d{1,4})?)\s*(gib|gb|g|mib|mb|m|kib|kb|k|字节|b)(?![a-z])/g,
    (_, op: string, num: string, unit: string) => {
      const n = Number(num) * 1024 ** ({ g: 3, m: 2, k: 1 }[unit[0]] ?? 0)
      const cmp = ['小于等于', '不超过', '不大于', '至多', '<=', '≤'].includes(op)
        ? '≤'
        : ['大于等于', '不少于', '不小于', '至少', '>=', '≥'].includes(op)
          ? '≥'
          : ['小于', '<'].includes(op)
            ? '<'
            : '>'
      sizes.push((size) =>
        cmp === '≤' ? size <= n : cmp === '≥' ? size >= n : cmp === '<' ? size < n : size > n,
      )
      facets.push(cmp + ' ' + num + ' ' + unit.toUpperCase())
      return ' '
    },
  )
  const tone = take(/(?:红|橙|黄|绿|青|蓝|紫|粉|棕|黑|白|灰)色(?=的|封面|图片|照片|\s|$)/)
  if (tone) facets.push(tone + '封面')
  const category = take(
    /电子表格|演示文稿|压缩包|安装包|表格|(?<![a-z0-9.])(?:pdf|zip|rar|7z|exe|xlsx|xls|excel|pptx|ppt|word|docx|doc|png|jpeg|jpg|mp4|mp3|txt|md|csv|flac|heic|webp|epub|mov|mkv|wav)(?![a-z0-9])/,
  )
  if (category) facets.push(category.toUpperCase())
  const kind = take(/图片|照片|图像|视频|影片|音乐|音频|软件|文档/)
  if (kind) facets.push(kind)
  const subjects: string[][] = []
  const subjectWords = Object.keys(cues).join('|')
  text = text.replace(
    new RegExp('(?:' + subjectWords + ')(?:\\s*或(?:者)?\\s*(?:' + subjectWords + '))*', 'g'),
    (term) => {
      subjects.push(term.split(/\s*或(?:者)?\s*/).flatMap((s) => cues[s]))
      return ' '
    },
  )
  text = text
    .replace(/^(?:请|麻烦)?(?:帮我|帮忙)?(?:找回|找一下|找找|查一下|查找|搜索|帮我找|找出|搜一下|找)/, ' ')
    .replace(
      /(?:下载|归档|整理|保存|移动|收过|改名)(?:过)?的|(?:那个|那份|那些|关于|有关|封面是|封面为|封面|好像是|好像|应该是|文件类型|格式为)/g,
      ' ',
    )
    .replace(/[\s，。！、,?？:]+/g, ' ')
    .split(' ')
    .map((w) => w.replace(/^的|的$/g, ''))
    .filter((w) => w && w !== '文件' && w !== '资料')
    .join(' ')
  const words = text.trim().split(/\s+/).filter(Boolean).map(normalize)
  const extensions = category ? (exts[category] ?? [category]) : null
  const common = (r: SearchRecord) => {
    if (kind && (r.directory || typeWords[kind] !== r.kind)) return false
    if (extensions && (r.directory || !extensions.includes(ext(r.destination)))) return false
    if (tone && tone !== r.tone) return false
    if (!inPlace(r.source, from) || (sizes.length && (r.directory || !sizes.every((test) => test(r.size)))))
      return false
    if (fileName && ![leaf(r.source), leaf(r.destination)].some((s) => fold(s).includes(fileName[1])))
      return false
    const haystack = fold(
      [r.source, r.destination, r.heading, r.group, r.project, r.reason, r.note].join('\n'),
    )
    const compact = normalize(haystack)
    return (
      required.every((term) => haystack.includes(term)) &&
      !exclude.some((term) => compact.includes(normalize(term))) &&
      words.every((word) => compact.includes(word)) &&
      subjects.every((group) => group.some((alias) => compact.includes(alias)))
    )
  }
  const matches = (r: Entry) => {
    const time = reversed ? r.reverted : r.time
    if (range && (!time || time < range.from || time >= range.to)) return false
    if (
      status &&
      (status === '需复核'
        ? !needsReview(r)
        : status === '撤销未完成'
          ? !undoFailed(r)
          : reversed
            ? r.status !== 'undone'
            : r.status !== 'moved')
    )
      return false
    if (how && r.automatic !== how.startsWith('自动')) return false
    return inPlace(r.destination, into) && common(r)
  }
  const matchesItem = (i: Item) =>
    common({
      source: i.from,
      destination: i.to || i.from,
      kind: i.kind,
      directory: i.directory,
      heading: i.insight.title,
      tone: i.insight.tone,
      group: i.group,
      project: i.insight.bundle,
      reason: i.reason,
      note: i.insight.suggestion,
      size: i.size,
    })
  return { facets, matches, matchesItem, archiveOnly, byReverted: reversed }
}
