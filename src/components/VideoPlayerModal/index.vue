<script setup lang="ts">
import { NButton, NModal, NRadioGroup, NRadioButton, NSpin } from 'naive-ui'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  videoClose,
  videoOpen,
  videoSaveProgress,
  toDesktopError,
  type DesktopError,
  type VideoOpenResult
} from '../../api'

import { useSession } from '../../composables/useSession'

const { currentAccountId } = useSession()
const accountId = currentAccountId.value
let disposed = false
const props = defineProps<{ fileId: string; fileName: string }>()
const emit = defineEmits<{ close: [] }>()

type PlayMode = 'transcode' | 'source'

const mode = ref<PlayMode>('transcode')
const definition = ref('')
const session = ref<VideoOpenResult | null>(null)
const loading = ref(false)
const error = ref<DesktopError | null>(null)
const videoElement = ref<HTMLVideoElement | null>(null)

let progressTimer: number | null = null
let lastSavedAt = 0
let seekApplied = false
/** 打开结果回填清晰度时跳过 watch，避免二次 video_open。 */
let applyingOpenResult = false

onMounted(() => {
  void openSession()
  // 周期保存观看进度；结束后单独按“已看完”保存。
  progressTimer = window.setInterval(() => {
    void saveProgress(false)
  }, 30_000)
})

onBeforeUnmount(() => {
  if (progressTimer !== null) window.clearInterval(progressTimer)
  disposed = true
  void saveProgress(false)
  void releaseSession()
})

watch(mode, () => {
  applyingOpenResult = true
  definition.value = ''
  applyingOpenResult = false
  seekApplied = false
  void openSession()
})
watch(definition, (next) => {
  if (applyingOpenResult) return
  if (session.value && next === session.value.definition) return
  void openSession()
})

async function releaseSession() {
  const current = session.value
  if (!current) return
  session.value = null
  await videoClose(current.sessionId).catch(() => undefined)
}

async function openSession() {
  await releaseSession()
  if (disposed || !accountId || currentAccountId.value !== accountId) return
  loading.value = true
  error.value = null
  try {
    const result = await videoOpen(
      mode.value === 'source'
        ? { mode: 'source', fileId: props.fileId }
        : {
            mode: 'transcode',
            fileId: props.fileId,
            definition: definition.value || undefined
          },
      accountId
    )
    if (disposed || currentAccountId.value !== accountId) {
      await videoClose(result.sessionId)
      return
    }
    applyingOpenResult = true
    session.value = result
    definition.value = result.definition
    applyingOpenResult = false
  } catch (reason) {
    error.value = toDesktopError(reason)
  } finally {
    loading.value = false
  }
}

// 代理已把上游字幕登记为 127.0.0.1 地址，并在响应时将 SRT 转为 WebVTT；
// 代理路径无扩展名，不能再按 .srt/.vtt 过滤，否则轨全部被丢掉。
const playableSubtitles = computed(() => session.value?.subtitles ?? [])

// 云端续播：只在新会话的首个媒体元素上 seek 一次；接近结尾不再续。
function onVideoLoaded(event: Event) {
  const element = event.target as HTMLVideoElement
  const resume = session.value?.resumeSeconds
  if (!resume || seekApplied || !element.duration || resume < 5 || element.duration - resume < 10) {
    return
  }
  seekApplied = true
  element.currentTime = resume
}

async function saveProgress(watchEnd: boolean) {
  if (!accountId || currentAccountId.value !== accountId) return
  const element = videoElement.value
  if (!element || !element.duration || Number.isNaN(element.currentTime)) return
  // 起播 3 秒内的周期保存与重复保存直接跳过，避免无意义请求。
  if (!watchEnd && element.currentTime < 3) return
  if (!watchEnd && element.currentTime === lastSavedAt) return
  lastSavedAt = element.currentTime
  await videoSaveProgress(props.fileId, Math.floor(element.currentTime), watchEnd, accountId).catch(
    () => undefined
  )
}

function onEnded() {
  void saveProgress(true)
}

async function requestClose() {
  await saveProgress(false)
  await releaseSession()
  emit('close')
}
</script>

<template>
  <n-modal :show="true" @update:show="(value: boolean) => !value && requestClose()">
    <div class="player-shell">
      <header class="player-head">
        <p class="player-title">{{ fileName }}</p>
        <div class="player-controls">
          <n-radio-group v-if="session" v-model:value="mode" size="small">
            <n-radio-button value="transcode">转码</n-radio-button>
            <n-radio-button value="source">源文件</n-radio-button>
          </n-radio-group>
          <n-radio-group
            v-if="mode === 'transcode' && session && session.definitions.length > 1"
            v-model:value="definition"
            size="small"
          >
            <n-radio-button
              v-for="item in session.definitions"
              :key="item"
              :value="item"
              :label="item"
            />
          </n-radio-group>
          <n-button secondary size="small" @click="requestClose">关闭</n-button>
        </div>
      </header>
      <div class="player-stage">
        <n-spin v-if="loading && !session" class="player-spin" />
        <video
          v-if="session"
          ref="videoElement"
          :key="session.url"
          class="player-video"
          controls
          autoplay
          :src="session.url"
          @loadedmetadata="onVideoLoaded"
          @ended="onEnded"
        >
          <track
            v-for="subtitle in playableSubtitles"
            :key="subtitle.sid"
            kind="subtitles"
            :label="subtitle.name"
            :lang="subtitle.language ?? ''"
            :src="subtitle.url"
          />
        </video>
        <p v-if="error" class="player-error">{{ error.message }}</p>
      </div>
    </div>
  </n-modal>
</template>

<style lang="less" scoped>
@import './VideoPlayerModal.less';
</style>
