import { writeFileSync } from 'node:fs'
// The two semicircular strokes form an S. The individual ticks match the live desktop ring.
const tones = [
  '#1746FF',
  '#3155FF',
  '#4E40FF',
  '#8540FF',
  '#B837FF',
  '#E834B7',
  '#FA4541',
  '#FF6828',
  '#FF9600',
  '#FFB600',
  '#08C870',
  '#08BFAC',
  '#0C86FD',
  '#1746FF',
]
let ink = ''
for (let i = 0; i < 2; i++) {
  for (let k = 0; k < 27; k++) {
    const t = k / 26,
      angle = ((i === 0 ? -30 - 240 * t : -90 + 240 * t) * Math.PI) / 180
    const x = 256,
      y = i === 0 ? 173 : 339
    const delta = Math.sin(t * Math.PI) * 8
    const point = (r) =>
      [(x + Math.cos(angle) * r).toFixed(1), (y + Math.sin(angle) * r).toFixed(1)].join(',')
    const color = tones[Math.floor((i + t) * 6.5)]
    ink += '<path stroke="' + color + '" d="M' + point(57 - delta) + ' L' + point(109 + delta) + '"/>'
  }
}
writeFileSync(
  'public/mark.svg',
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512"><rect x="10" y="10" width="492" height="492" rx="123" fill="white" stroke="#E6E9ED" stroke-width="4"/><g stroke-width="12" stroke-linecap="round" fill="none">' +
    ink +
    '</g><path fill="#ffdb00" d="M373 388h53l-9 52h-53z"/></svg>',
)
