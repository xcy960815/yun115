<script setup lang="ts">
import { NButton, NCheckbox, NDropdown } from 'naive-ui'
import { useDownloadsPage } from '../composables/useDownloadsPage'
import ListEmptyState from '../components/ListEmptyState.vue'
import styles from '../styles/transfer.module.css'
import filesStyles from '../styles/files.module.css'
import sharedStyles from '../styles/shared.module.css'

const {
  refreshAll,
  switchTab,
  rowChecked,
  toggleSelected,
  selectAllPage,
  invertSelection,
  clearSelection,
  onRowContextMenu,
  onCtxMenuSelect,
  authenticated,
  downloads,
  cancelDownloadFlow,
  pauseDownloadFlow,
  resumeDownloadFlow,
  retryDownloadFlow,
  openDownloadedFile,
  revealDownloadedFile,
  downloadStatusText,
  downloadPercent,
  uploads,
  cancelUploadFlow,
  retryUploadFlow,
  uploadStatusText,
  uploadPercent,
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  activeTab,
  currentTasks,
  selectedTasks,
  selectedBytes,
  unfinishedCount,
  currentError,
  ctxMenuOptions,
  formatBytes
} = useDownloadsPage()
</script>

<template>
  <main :class="filesStyles['files-page']">
    <header role="tablist" aria-label="传输管理" :class="styles['transfer-tabs']">
      <button
        type="button"
        role="tab"
        :aria-selected="activeTab === 'downloads'"
        @click="switchTab('downloads')"
        :class="[
          styles['transfer-tab'],
          activeTab === 'downloads' ? styles['is-active'] : undefined
        ]"
      >
        下载管理
      </button>
      <button
        type="button"
        role="tab"
        :aria-selected="activeTab === 'uploads'"
        @click="switchTab('uploads')"
        :class="[styles['transfer-tab'], activeTab === 'uploads' ? styles['is-active'] : undefined]"
      >
        上传管理
      </button>
    </header>

    <section
      aria-label="传输操作"
      :class="[
        filesStyles['files-actions'],
        filesStyles['files-actions--plain'],
        styles['transfer-actions']
      ]"
    >
      <button
        type="button"
        title="刷新下载与上传任务"
        @click="refreshAll"
        :class="filesStyles['files-action']"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M19 12a7 7 0 1 1-2.05-4.95M19 4v3.5h-3.5"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        刷新
      </button>
    </section>

    <p v-if="currentError" :class="sharedStyles['error-banner']">{{ currentError.message }}</p>

    <template v-if="activeTab === 'downloads'">
      <section
        v-if="downloads.length"
        aria-label="下载任务"
        :class="[filesStyles['files-table-wrap'], styles['transfer-table-panel']]"
      >
        <div @contextmenu="onEmptyContextMenu" :class="filesStyles['files-table-scroll']">
          <table :class="[filesStyles['files-table'], styles['transfer-table']]">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 84px" :class="filesStyles['files-cell-center']">大小</th>
                <th style="width: 190px" :class="filesStyles['files-cell-center']">进度</th>
                <th style="width: 84px" :class="filesStyles['files-cell-center']">状态</th>
                <th style="width: 190px"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in downloads"
                :key="task.id"
                @contextmenu="onRowContextMenu($event, task)"
                :class="[rowChecked(task) ? filesStyles['is-selected'] : undefined]"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task)"
                    @update:checked="() => toggleSelected(task)"
                  />
                </td>
                <td>
                  <span :class="filesStyles['files-name-cell']">
                    <svg
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                      :class="filesStyles['files-file-icon']"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span :class="filesStyles['files-name-stack']">
                      <span :title="task.fileName" :class="filesStyles['item-name']">{{
                        task.fileName
                      }}</span>
                      <span
                        v-if="task.status === 'failed' && task.error"
                        :title="task.error.message"
                        :class="styles['transfer-task-error']"
                        >{{ task.error.message }}</span
                      >
                      <span
                        v-else
                        :title="task.destination"
                        :class="[filesStyles['files-name-url'], styles['transfer-name-clip']]"
                        >{{ task.destination }}</span
                      >
                    </span>
                  </span>
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-num']]">
                  {{ task.bytesTotal > 0 ? formatBytes(task.bytesTotal) : '—' }}
                </td>
                <td :class="styles['transfer-progress-cell']">
                  <template v-if="task.bytesTotal > 0">
                    <n-progress
                      type="line"
                      :percentage="downloadPercent(task)"
                      :show-indicator="false"
                    />
                    <span :class="styles['transfer-progress-meta']">
                      {{ downloadPercent(task) }}% · {{ formatBytes(task.bytesDone) }} /
                      {{ formatBytes(task.bytesTotal) }}
                    </span>
                  </template>
                  <span
                    v-else-if="task.status === 'paused'"
                    :class="styles['transfer-progress-meta']"
                  >
                    已暂停，已下载分片会保留
                  </span>
                  <span v-else :class="styles['transfer-progress-meta']">等待任务开始…</span>
                </td>
                <td :class="filesStyles['files-cell-center']">
                  <span
                    :class="[
                      sharedStyles['download-status'],
                      styles['transfer-status'],
                      sharedStyles[`status--${task.status}`]
                    ]"
                    >{{ downloadStatusText(task) }}</span
                  >
                </td>
                <td>
                  <div :class="styles['transfer-task-actions']">
                    <n-button
                      v-if="task.status === 'queued' || task.status === 'downloading'"
                      secondary
                      size="small"
                      @click="pauseDownloadFlow(task)"
                    >
                      暂停
                    </n-button>
                    <n-button
                      v-if="task.status === 'paused'"
                      secondary
                      size="small"
                      @click="resumeDownloadFlow(task)"
                    >
                      继续
                    </n-button>
                    <n-button
                      v-if="
                        task.status === 'queued' ||
                        task.status === 'downloading' ||
                        task.status === 'paused'
                      "
                      secondary
                      size="small"
                      @click="cancelDownloadFlow(task)"
                    >
                      取消
                    </n-button>
                    <n-button
                      v-if="task.status === 'cancelled' || task.status === 'failed'"
                      secondary
                      size="small"
                      @click="retryDownloadFlow(task)"
                    >
                      重试
                    </n-button>
                    <template v-if="task.status === 'completed'">
                      <n-button secondary size="small" @click="openDownloadedFile(task)">
                        打开文件
                      </n-button>
                      <n-button secondary size="small" @click="revealDownloadedFile(task)">
                        所在文件夹
                      </n-button>
                    </template>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <ListEmptyState
        v-else
        variant="download"
        title="暂无下载任务"
        @contextmenu="onEmptyContextMenu"
        :class="styles['transfer-empty']"
      >
        <template v-if="!authenticated">登录后可以从文件列表中选择文件进行下载</template>
        <template v-else>还没有添加任何下载任务<br />可以从文件列表中选择文件进行下载</template>
      </ListEmptyState>
    </template>

    <template v-else>
      <section
        v-if="uploads.length"
        aria-label="上传任务"
        :class="[filesStyles['files-table-wrap'], styles['transfer-table-panel']]"
      >
        <div @contextmenu="onEmptyContextMenu" :class="filesStyles['files-table-scroll']">
          <table :class="[filesStyles['files-table'], styles['transfer-table']]">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 84px" :class="filesStyles['files-cell-center']">大小</th>
                <th style="width: 190px" :class="filesStyles['files-cell-center']">进度</th>
                <th style="width: 84px" :class="filesStyles['files-cell-center']">状态</th>
                <th style="width: 190px"></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in uploads"
                :key="task.id"
                @contextmenu="onRowContextMenu($event, task)"
                :class="[rowChecked(task) ? filesStyles['is-selected'] : undefined]"
              >
                <td @click.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task)"
                    @update:checked="() => toggleSelected(task)"
                  />
                </td>
                <td>
                  <span :class="filesStyles['files-name-cell']">
                    <svg
                      viewBox="0 0 24 24"
                      fill="none"
                      aria-hidden="true"
                      :class="filesStyles['files-file-icon']"
                    >
                      <path
                        d="M6.5 3.5h7L18 8v11a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z"
                        stroke="currentColor"
                        stroke-width="1.6"
                        stroke-linejoin="round"
                      />
                      <path d="M13.5 3.5V8H18" stroke="currentColor" stroke-width="1.6" />
                    </svg>
                    <span :class="filesStyles['files-name-stack']">
                      <span :title="task.localPath" :class="filesStyles['item-name']">{{
                        task.relativePath || task.fileName
                      }}</span>
                      <span
                        v-if="task.status === 'failed' && task.error"
                        :title="task.error.message"
                        :class="styles['transfer-task-error']"
                        >{{ task.error.message }}</span
                      >
                      <span
                        v-else
                        :title="task.localPath"
                        :class="[filesStyles['files-name-url'], styles['transfer-name-clip']]"
                        >{{ task.localPath }}</span
                      >
                    </span>
                  </span>
                </td>
                <td :class="[filesStyles['files-cell-center'], filesStyles['files-cell-num']]">
                  {{ task.bytesTotal > 0 ? formatBytes(task.bytesTotal) : '—' }}
                </td>
                <td :class="styles['transfer-progress-cell']">
                  <template v-if="task.bytesTotal > 0">
                    <n-progress
                      type="line"
                      :percentage="uploadPercent(task)"
                      :show-indicator="false"
                    />
                    <span :class="styles['transfer-progress-meta']">
                      {{ uploadPercent(task) }}% · {{ formatBytes(task.bytesDone) }} /
                      {{ formatBytes(task.bytesTotal) }}
                      <template v-if="task.instant"> · 秒传</template>
                    </span>
                  </template>
                  <span
                    v-else-if="task.status === 'hashing'"
                    :class="styles['transfer-progress-meta']"
                  >
                    正在准备…
                  </span>
                  <span v-else :class="styles['transfer-progress-meta']">等待任务开始…</span>
                </td>
                <td :class="filesStyles['files-cell-center']">
                  <span
                    :class="[
                      sharedStyles['download-status'],
                      styles['transfer-status'],
                      sharedStyles[`status--${task.status}`]
                    ]"
                    >{{ uploadStatusText(task) }}</span
                  >
                </td>
                <td>
                  <div :class="styles['transfer-task-actions']">
                    <n-button
                      v-if="
                        task.status === 'queued' ||
                        task.status === 'hashing' ||
                        task.status === 'uploading'
                      "
                      secondary
                      size="small"
                      @click="cancelUploadFlow(task)"
                    >
                      取消
                    </n-button>
                    <n-button
                      v-if="task.status === 'cancelled' || task.status === 'failed'"
                      secondary
                      size="small"
                      @click="retryUploadFlow(task)"
                    >
                      重试
                    </n-button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <ListEmptyState
        v-else
        variant="upload"
        title="暂无上传任务"
        @contextmenu="onEmptyContextMenu"
        :class="styles['transfer-empty']"
      >
        <template v-if="!authenticated">登录后可以在主页当前目录上传文件</template>
        <template v-else
          >还没有添加上传任务<br />可以在主页当前目录点击「上传文件」加入队列</template
        >
      </ListEmptyState>
    </template>

    <footer :class="filesStyles['files-bottom-bar']">
      <button
        type="button"
        :disabled="currentTasks.length === 0"
        @click="selectAllPage"
        :class="filesStyles['files-link-btn']"
      >
        全选
      </button>
      <button
        type="button"
        :disabled="currentTasks.length === 0"
        @click="invertSelection"
        :class="filesStyles['files-link-btn']"
      >
        反选
      </button>
      <span :class="filesStyles['files-count']">共 {{ currentTasks.length }} 个</span>
      <span
        v-if="selectedTasks.length"
        :class="[filesStyles['files-count'], styles['files-count--selected']]"
      >
        已选 {{ selectedTasks.length }} 项<template v-if="selectedBytes > 0"
          >，共 {{ formatBytes(selectedBytes) }}</template
        >
      </span>
      <button
        v-if="selectedTasks.length"
        type="button"
        @click="clearSelection"
        :class="filesStyles['files-link-btn']"
      >
        清除
      </button>
      <div :class="filesStyles['files-bottom-right']">
        <span :class="filesStyles['files-count']">未完成: {{ unfinishedCount }} 个</span>
      </div>
    </footer>

    <n-dropdown
      placement="bottom-start"
      trigger="manual"
      :x="ctxMenuX"
      :y="ctxMenuY"
      :show="ctxMenuShow"
      :options="ctxMenuOptions"
      @select="onCtxMenuSelect"
      @update:show="onCtxMenuShowUpdate"
    />
  </main>
</template>
