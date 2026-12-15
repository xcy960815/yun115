<script setup lang="ts">
import { computed } from 'vue'

type CircleSpec = [cx: number, cy: number, r: number, fill?: string]
type RectSpec = [x: number, y: number, w: number, h: number, rx?: number, fill?: string]
type FillPathSpec = [d: string, fill?: string]

interface IconDef {
  viewBox?: string
  sw?: number
  paths?: string[]
  fills?: FillPathSpec[]
  circles?: CircleSpec[]
  rects?: RectSpec[]
}

const ICONS = {
  'brand-mark': {
    viewBox: '0 0 40 40',
    sw: 2.4,
    rects: [[0, 0, 40, 40, 11, 'currentColor']],
    fills: [['M20 10v12m0 0 5-5m-5 5-5-5M12 26v3h16v-3', 'none']],
    paths: []
  },
  refresh: {
    sw: 1.8,
    paths: ['M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5']
  },
  trash: {
    paths: ['M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7']
  },
  'trash-alt': {
    paths: [
      'M9 4h6m-8 3h10M7 7l-.7 11.3a1.6 1.6 0 0 0 1.6 1.7h8.2a1.6 1.6 0 0 0 1.6-1.7L17 7m-10 0 2-3h6l2 3'
    ]
  },
  restore: {
    paths: ['M4.5 12a7.5 7.5 0 1 1 2.2 5.3M4.5 12V7.5m0 4.5H9']
  },
  'chevron-left': { sw: 1.8, paths: ['m14 6-6 6 6 6'] },
  'chevron-right': { sw: 1.8, paths: ['m10 6 6 6-6 6'] },
  'chevron-right-sm': { sw: 1.8, paths: ['m9 6 6 6-6 6'] },
  'chevron-down': { sw: 1.8, paths: ['m7 10 5 5 5-5'] },
  close: { sw: 1.8, paths: ['m6 6 12 12M18 6 6 18'] },
  'close-sm': { sw: 1.8, paths: ['m7 7 10 10M17 7 7 17'] },
  search: {
    circles: [[10.5, 10.5, 5.5]],
    paths: ['m15 15 4 4']
  },
  'search-bold': {
    sw: 1.8,
    circles: [[10.5, 10.5, 5.5]],
    paths: ['m15 15 4 4']
  },
  user: {
    circles: [[12, 8, 3.2]],
    paths: ['M5.5 19c.8-3.2 3.3-5 6.5-5s5.7 1.8 6.5 5']
  },
  info: {
    circles: [[12, 12, 8.5]],
    paths: ['M12 11v5M12 8h.01']
  },
  warn: {
    circles: [[12, 12, 8.5]],
    paths: ['M12 7.5v5M12 16h.01']
  },
  'folder-filled': {
    fills: [
      [
        'M3 6.9c0-.9.7-1.6 1.6-1.6h4.2c.5 0 1 .23 1.3.63l1 1.27h8.3c.9 0 1.6.7 1.6 1.6v1.3H3V6.9Z',
        '#f0a53a'
      ],
      ['M3 9.8h18v7.6c0 .9-.7 1.6-1.6 1.6H4.6c-.9 0-1.6-.7-1.6-1.6V9.8Z', '#ffcd4d']
    ]
  },
  'folder-outline': {
    sw: 1.6,
    paths: [
      'M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z'
    ]
  },
  'folder-upload': {
    paths: [
      'M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z',
      'M12 17V10m0 0-2.5 2.5M12 10l2.5 2.5'
    ]
  },
  'folder-plus': {
    paths: [
      'M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z',
      'M12 11v5m-2.5-2.5h5'
    ]
  },
  file: {
    sw: 1.6,
    paths: [
      'M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z',
      'M13.5 3.5V8H18'
    ]
  },
  'file-video': {
    sw: 1.6,
    paths: [
      'M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z',
      'M13.5 3.5V8H18'
    ],
    fills: [['M10.2 10.6v4.8l4.3-2.4-4.3-2.4Z', 'currentColor']]
  },
  upload: { paths: ['M12 16V5m0 0-4 4m4-4 4 4M5 19h14'] },
  download: { paths: ['M12 5v11m0 0 4-4m-4 4-4-4M5 19h14'] },
  move: { paths: ['m9 5-4 4 4 4M5 9h10m-4 6 4 4 4-4m-4 4V9'] },
  copy: {
    rects: [[8.5, 8.5, 11, 11, 1.6]],
    paths: [
      'M15.5 5.5v-.4A1.6 1.6 0 0 0 13.9 3.5H5.6A1.6 1.6 0 0 0 4 5.1v8.3a1.6 1.6 0 0 0 1.6 1.6h.4'
    ]
  },
  home: { paths: ['M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-5v-6H10v6H5a1 1 0 0 1-1-1v-9.5Z'] },
  'arrow-up': { paths: ['M12 19V5m0 0-4 4m4-4 4 4'] },
  'arrow-down': { paths: ['M12 5v14m0 0-4-4m4 4 4-4'] },
  'cloud-download': {
    paths: [
      'M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z',
      'M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2'
    ]
  },
  transfer: { paths: ['M8 4v16m0 0-3-3m3 3 3-3M16 20V4m0 0-3 3m3-3 3 3'] },
  logout: {
    paths: ['M14 4h4a1.5 1.5 0 0 1 1.5 1.5v13A1.5 1.5 0 0 1 18 20h-4M10 8l-4 4 4 4M6 12h9']
  },
  crown: { paths: ['m4 7 4 4 4-6 4 6 4-4-1.5 11h-13L4 7Z'] },
  gear: { paths: ['M12 4v4m0 8v4M4 12h4m8 0h4'], circles: [[12, 12, 3.2]] },
  clock: { circles: [[12, 12, 8]], paths: ['M12 8v4l2.8 1.8'] },
  layers: { paths: ['m12 3 8 4.5-8 4.5-8-4.5L12 3Z', 'm4 12 8 4.5 8-4.5M4 16.5 12 21l8-4.5'] },
  speed: {
    paths: ['M5 18a8 8 0 1 1 14 0', 'm12 14 4-4'],
    circles: [[12, 14, 1, 'currentColor']]
  },
  tray: {
    paths: ['M4 13h4l1.5 3h5L16 13h4', 'M6 5h12l2 8v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1v-5l2-8Z']
  },
  save: {
    paths: [
      'M5 4h11l3 3v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z',
      'M8 4v5h7V4M8 20v-6h8v6'
    ]
  }
} satisfies Record<string, IconDef>

export type AppIconName = keyof typeof ICONS

const props = defineProps<{ name: AppIconName }>()
const def = computed<IconDef>(() => ICONS[props.name])
const sw = computed(() => def.value.sw ?? 1.7)
</script>

<template>
  <svg :viewBox="def.viewBox ?? '0 0 24 24'" fill="none" aria-hidden="true">
    <rect
      v-for="(r, i) in def.rects"
      :key="`r${i}`"
      :x="r[0]"
      :y="r[1]"
      :width="r[2]"
      :height="r[3]"
      :rx="r[4]"
      :fill="r[5] ?? 'none'"
      :stroke="r[5] ? undefined : 'currentColor'"
      :stroke-width="r[5] ? undefined : sw"
    />
    <circle
      v-for="(c, i) in def.circles"
      :key="`c${i}`"
      :cx="c[0]"
      :cy="c[1]"
      :r="c[2]"
      :fill="c[3] ?? 'none'"
      :stroke="c[3] ? undefined : 'currentColor'"
      :stroke-width="c[3] ? undefined : sw"
    />
    <path
      v-for="(d, i) in def.paths"
      :key="`p${i}`"
      :d="d"
      stroke="currentColor"
      :stroke-width="sw"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      v-for="(f, i) in def.fills"
      :key="`f${i}`"
      :d="f[0]"
      :fill="f[1] ?? 'none'"
      :stroke="f[1] === 'none' ? 'white' : undefined"
      :stroke-width="f[1] === 'none' ? sw : undefined"
      :stroke-linecap="f[1] === 'none' ? 'round' : undefined"
      :stroke-linejoin="f[1] === 'none' ? 'round' : undefined"
    />
  </svg>
</template>
