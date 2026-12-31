import type { Item, PreviewResult, Snapshot } from './api'

export const previewExtensions = ['jpg', 'jpeg', 'png', 'txt', 'pdf']
const previewKinds = ['image', 'pdf'] as const

export function extensionOf(name: string) {
  return name.toLowerCase().match(/\.([a-z0-9]+)$/)?.[1] ?? ''
}

// Pure gate for the "查看内容" panel. Returns a reason to show without asking
// the engine (so a closed permission or unsupported format triggers no read),
// or an empty string when a preview request may be sent. The engine repeats
// every check with authoritative state.
export function previewBlockedReason(item: Item, s: Snapshot) {
  if (item.directory) return '文件夹默认保留原位，不读取内部内容。'
  if (s.config.mode === 'rules') return '规则自动模式只使用文件名和类型，不读取文件内容。'
  if (!s.config.readContent)
    return '本机内容读取已关闭，只能查看整理方案。到设置中开启「本机内容识别」后才能查看原件。'
  if (!previewExtensions.includes(extensionOf(item.name)))
    return '暂不支持预览此格式，目前可查看 JPG、PNG、TXT 和 PDF 首页。'
  if (item.state === 'protected') return '受保护对象不读取内容：' + (item.reason || '保持原位') + '。'
  if (item.state === 'waiting') return '文件仍在下载或写入中，暂不读取内容。'
  if (!item.previewVersion) return '这份清单已更新，请关闭后重新打开文件。'
  return ''
}

// Carry a selection across a rescan only for the exact same unchanged file.
// `identity` comes from the kernel (path key + full Stamp); missing or changed
// identity (same-path replacement or in-place edit) never inherits selection.
export function inheritSelection(
  previous: string[],
  items: Item[],
  selectable: (item: Item) => boolean,
) {
  const identities = new Set(previous.filter(Boolean))
  if (!identities.size) return new Set<string>()
  return new Set(
    items
      .filter((item) => item.identity && identities.has(item.identity) && selectable(item))
      .map((item) => item.id),
  )
}

export function previewCaption(result: PreviewResult) {
  if (result.kind === 'text') {
    const encoding = result.encoding || 'UTF-8'
    const limit = result.limit ? Math.round(result.limit / 1024) : 32
    return result.truncated
      ? `文本 · ${encoding} · 只显示开头 ${limit} KiB，后面内容没有读取`
      : `文本 · ${encoding} · 已显示全文`
  }
  const size = `${result.width ?? 0} × ${result.height ?? 0}`
  if (result.kind === 'pdf') {
    const pages = result.pages ?? 1
    return `PDF 首页 · ${size} · 共 ${pages} 页，只渲染第 1 页`
  }
  return `图片缩略图 · ${size} · 等比缩小，长边不超过 1280 像素`
}

// Image and PDF previews are always PNG by contract. The frontend never uses
// a server-supplied MIME string to build a data URL.
export function previewDataUrl(result: PreviewResult) {
  if (!result.data || !previewKinds.includes(result.kind as (typeof previewKinds)[number])) return ''
  return `data:image/png;base64,${result.data}`
}
