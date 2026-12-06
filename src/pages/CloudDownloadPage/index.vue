<script setup lang="ts">
import {
  NButton,
  NCheckbox,
  NDropdown,
  NInput,
  NInputNumber,
  NModal,
  NRadio,
  NRadioGroup,
  NSelect,
  NSpin,
  NSwitch
} from 'naive-ui'
import { useCloudDownloadPage } from '../../composables/useCloudDownloadPage'
import ListEmptyState from '../../components/ListEmptyState/index.vue'

const addStatusLabels = {
  added: '成功',
  failed: '失败',
  unconfirmed: '待核对',
  notSubmitted: '未提交'
}
const {
  openAddModal,
  onAddMenuSelect,
  closeAddModal,
  onAddModalClosed,
  refreshAll,
  loadTasks,
  statusLabel,
  submitUrls,
  clearTorrentPreview,
  toggleTorrentFile,
  toggleTorrentSelectAll,
  previewBtFromCloud,
  previewBtFromLocal,
  confirmTorrentAdd,
  pickTxtLinks,
  openFolderPicker,
  enterFolderPickerDir,
  goFolderPickerPath,
  confirmFolderPicker,
  requestDeleteSelected,
  requestClear,
  viewTask,
  downloadSelectedTasks,
  copySelectedLinks,
  requestRetrySelected,
  openFilterModal,
  submitFilter,
  resetFilterForm,
  resetFilter,
  openExportModal,
  submitExportLinks,
  onRowContextMenu,
  onCtxMenuSelect,
  ctxMenuShow,
  ctxMenuX,
  ctxMenuY,
  onCtxMenuShowUpdate,
  onEmptyContextMenu,
  selectedTasks,
  rowChecked,
  toggleSelected,
  selectAllPage,
  invertSelection,
  clearSelection,
  tasks,
  page,
  pageCount,
  count,
  hasMore,
  loading,
  listError,
  quotaError,
  urlInput,
  wpPathId,
  writing,
  writeError,
  addOutcomes,
  addResultSummary,
  torrentFileId,
  btResult,
  torrentLocalOutcomes,
  torrentPreview,
  torrentPreviewSource,
  torrentWanted,
  previewingTorrent,
  quotaLabel,
  loggedOut,
  hasDownloadableSelected,
  hasCopyableSelected,
  hasRetryableSelected,
  torrentWantedCount,
  torrentAllSelected,
  torrentWantedSize,
  addMenuOptions,
  addModalOpen,
  addMode,
  compactMode,
  dropActive,
  txtCreateFolder,
  txtSourceName,
  folderPickerOpen,
  folderPickerPath,
  folderPickerDirs,
  folderPickerLoading,
  folderPickerError,
  folderPickerHasMore,
  loadMoreFolderPicker,
  retryFolderPicker,
  goFolderPickerRoot,
  onFolderPickerClosed,
  folderPickerCurrentName,
  ctxMenuOptions,
  filterModalOpen,
  filterType,
  filterKeyword,
  filterStatus,
  filterMaxPages,
  filterActive,
  filterError,
  filterSummary,
  exportModalOpen,
  exportScope,
  exporting,
  formatBytes,
  formatDate
} = useCloudDownloadPage()

const filterStatusOptions = [
  { label: '全部', value: 'all' },
  { label: '已完成', value: 'done' },
  { label: '已失败', value: 'failed' },
  { label: '进行中', value: 'inProgress' }
]
</script>

<template>
  <main class="files-page">
    <header class="files-title-row">
      <h1>云下载</h1>
      <span v-if="quotaLabel" class="files-title-caption">{{ quotaLabel }}</span>
      <span v-else-if="quotaError" class="files-title-caption">配额：{{ quotaError.message }}</span>
      <div class="files-crumbs-tools">
        <button
          type="button"
          :disabled="loading || writing || loggedOut"
          title="刷新"
          @click="refreshAll"
          :class="['files-tool-btn', 'is-icon']"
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
        </button>
        <div class="cloud-add-split">
          <n-button type="primary" :disabled="loggedOut" @click="openAddModal('urls')">
            <span class="primary-btn-content">
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="M7.5 18h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.5 1.6A3.5 3.5 0 0 0 7.5 18Z"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linejoin="round"
                />
                <path
                  d="M12 10v5m0 0 2.2-2.2M12 15l-2.2-2.2"
                  stroke="currentColor"
                  stroke-width="1.7"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
              云下载
            </span>
          </n-button>
          <n-dropdown trigger="click" :options="addMenuOptions" @select="onAddMenuSelect">
            <button
              type="button"
              :disabled="loggedOut"
              title="更多添加方式"
              aria-label="更多添加方式"
              class="cloud-add-caret"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m7 10 5 5 5-5"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                />
              </svg>
            </button>
          </n-dropdown>
        </div>
      </div>
    </header>

    <section aria-label="云下载操作" :class="['files-actions', 'files-actions--plain']">
      <button
        type="button"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(false)"
        class="files-action"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10m-1.2 0-.8 12.2a1.5 1.5 0 0 1-1.5 1.4H9.5a1.5 1.5 0 0 1-1.5-1.4L7.2 7"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务
      </button>
      <button
        type="button"
        :disabled="writing || selectedTasks.length === 0"
        @click="requestDeleteSelected(true)"
        class="files-action"
      >
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 4h6m-8 3h10M7 7l-.7 11.3a1.6 1.6 0 0 0 1.6 1.7h8.2a1.6 1.6 0 0 0 1.6-1.7L17 7m-10 0 2-3h6l2 3"
            stroke="currentColor"
            stroke-width="1.7"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
        删除任务并删源文件
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        :disabled="writing || loggedOut || !hasDownloadableSelected"
        @click="downloadSelectedTasks"
        class="files-action"
      >
        下载
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut || !hasCopyableSelected"
        @click="copySelectedLinks"
        class="files-action"
      >
        复制链接
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut || !hasRetryableSelected"
        @click="requestRetrySelected"
        class="files-action"
      >
        重试
      </button>
      <button
        type="button"
        :disabled="loading || loggedOut"
        @click="openFilterModal"
        class="files-action"
      >
        筛选
      </button>
      <button
        type="button"
        :disabled="exporting || loggedOut"
        @click="openExportModal"
        class="files-action"
      >
        导出链接
      </button>

      <span class="files-action-divider" />

      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('done')"
        class="files-action"
      >
        清空已完成
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('failed')"
        class="files-action"
      >
        清空失败
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('inProgress')"
        class="files-action"
      >
        清空进行中
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('all')"
        class="files-action"
      >
        清空全部
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('doneWithFile')"
        class="files-action"
      >
        清空已完成（含源文件）
      </button>
      <button
        type="button"
        :disabled="writing || loggedOut"
        @click="requestClear('allWithFile')"
        class="files-action"
      >
        清空全部（含源文件）
      </button>
    </section>

    <p v-if="writeError && !addModalOpen" class="error-banner">
      {{ writeError.message }}
    </p>

    <p v-if="listError" class="error-banner">
      {{ listError.message }}
      <n-button text type="primary" @click="loadTasks(1)">重试</n-button>
    </p>

    <div v-if="filterActive" class="cloud-filter-bar">
      <span>{{ filterSummary }}</span>
      <button type="button" :disabled="loading" @click="resetFilter" class="files-link-btn">
        重置筛选
      </button>
    </div>

    <section class="files-table-wrap">
      <n-spin :show="loading">
        <div v-if="tasks.length" @contextmenu="onEmptyContextMenu" class="files-table-scroll">
          <table class="files-table">
            <thead>
              <tr>
                <th style="width: 40px"></th>
                <th>文件名</th>
                <th style="width: 88px" class="files-cell-center">状态</th>
                <th style="width: 72px" class="files-cell-center">进度</th>
                <th style="width: 104px" class="files-cell-center">大小</th>
                <th style="width: 140px" class="files-cell-center">添加时间</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="task in tasks"
                :key="task.infoHash"
                @contextmenu="onRowContextMenu($event, task)"
                @dblclick="viewTask(task)"
                :class="[rowChecked(task) ? 'is-selected' : undefined]"
              >
                <td @click.stop @dblclick.stop>
                  <n-checkbox
                    size="small"
                    :checked="rowChecked(task)"
                    :disabled="loading"
                    @update:checked="() => toggleSelected(task)"
                  />
                </td>
                <td>
                  <span class="files-name-stack">
                    <span :title="task.name" class="item-name">{{
                      task.name || '（未命名任务）'
                    }}</span>
                    <span v-if="task.url" :title="task.url" class="files-name-url">{{
                      task.url
                    }}</span>
                  </span>
                </td>
                <td :class="['files-cell-center', 'files-cell-muted']">
                  {{ statusLabel(task.status) }}
                </td>
                <td :class="['files-cell-center', 'files-cell-num']">
                  {{ Math.floor(task.percentDone) }}%
                </td>
                <td :class="['files-cell-center', 'files-cell-num']">
                  {{ task.size > 0 ? formatBytes(task.size) : '—' }}
                </td>
                <td :class="['files-cell-center', 'files-cell-muted', 'files-cell-num']">
                  {{ formatDate(task.addTime) }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-else-if="loading" class="spin-placeholder" />
        <ListEmptyState
          v-else
          variant="cloud"
          :title="loggedOut ? '未登录' : '暂无云下载任务'"
          @contextmenu="onEmptyContextMenu"
        >
          <template v-if="loggedOut">登录后可添加云下载任务、查看配额与任务列表。</template>
          <template v-else>还没有添加任何云下载任务<br />点击上方按钮开始添加任务</template>
        </ListEmptyState>
      </n-spin>

      <footer class="files-bottom-bar">
        <button
          type="button"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="selectAllPage"
          class="files-link-btn"
        >
          全选
        </button>
        <button
          type="button"
          :disabled="loading || tasks.length === 0 || loggedOut"
          @click="invertSelection"
          class="files-link-btn"
        >
          反选
        </button>
        <span class="files-count">{{
          count === 0 ? '共 0 项' : `第 ${page} / ${Math.max(pageCount, 1)} 页，共 ${count} 项`
        }}</span>
        <button
          v-if="selectedTasks.length > 0"
          type="button"
          :disabled="loading"
          @click="clearSelection"
          class="files-link-btn"
        >
          清除
        </button>
        <div class="files-bottom-right">
          <button
            type="button"
            :disabled="page <= 1 || loading || loggedOut"
            title="上一页"
            @click="loadTasks(page - 1)"
            class="page-step"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m14 6-6 6 6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
          <button
            type="button"
            :disabled="!hasMore || loading || loggedOut"
            title="下一页"
            @click="loadTasks(page + 1)"
            class="page-step"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m10 6 6 6-6 6"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
            </svg>
          </button>
        </div>
      </footer>
    </section>

    <n-modal
      v-model:show="addModalOpen"
      :mask-closable="!folderPickerOpen && !writing && !previewingTorrent"
      :close-on-esc="!folderPickerOpen && !writing && !previewingTorrent"
      @after-leave="onAddModalClosed"
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-label="创建云下载任务"
        :class="[
          'cloud-add-modal',
          compactMode ? 'is-compact' : undefined,
          dropActive ? 'is-drop-active' : undefined
        ]"
      >
        <header class="cloud-add-head">
          <h2>创建云下载任务</h2>
          <div class="cloud-add-head-actions">
            <label class="cloud-add-compact">
              <span>精简模式</span>
              <n-switch
                v-model:value="compactMode"
                size="small"
                :disabled="writing || previewingTorrent"
              />
            </label>
            <button
              type="button"
              :disabled="writing || previewingTorrent"
              title="关闭"
              aria-label="关闭"
              @click="closeAddModal"
              class="cloud-add-close"
            >
              <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
                <path
                  d="m6 6 12 12M18 6 6 18"
                  stroke="currentColor"
                  stroke-width="1.8"
                  stroke-linecap="round"
                />
              </svg>
            </button>
          </div>
        </header>

        <div class="cloud-add-body">
          <div
            v-if="!compactMode"
            aria-label="拖放区域"
            :class="['cloud-add-drop', dropActive ? 'is-active' : undefined]"
          >
            <p class="cloud-add-drop__hint">
              {{
                dropActive
                  ? '松开以添加 .torrent 或链接 .txt'
                  : '拖放包含链接的 TXT 文件或 BT 种子文件到这里'
              }}
            </p>
            <p class="cloud-add-drop__or">或者</p>
            <div class="cloud-add-drop-actions">
              <button
                type="button"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="pickTxtLinks"
                :class="['files-link-btn', 'cloud-add-drop-link']"
              >
                浏览 TXT 文件
              </button>
              <span class="muted">/</span>
              <button
                type="button"
                :disabled="writing || previewingTorrent || loggedOut"
                @click="previewBtFromLocal"
                :class="['files-link-btn', 'cloud-add-drop-link']"
              >
                浏览种子文件
              </button>
            </div>
          </div>

          <label v-if="!compactMode || addMode === 'urls'" class="cloud-add-label">
            <span>下载链接</span>
            <n-input
              v-model:value="urlInput"
              type="textarea"
              :rows="compactMode ? 4 : 7"
              :disabled="writing || loggedOut"
              placeholder="支持 HTTP、HTTPS、FTP、磁力链接和电驴链接；每行一条，超过 100 条会自动分批创建。"
            />
          </label>

          <div class="cloud-add-folder">
            <span>保存目录</span>
            <div class="cloud-add-folder-row">
              <n-input
                v-model:value="wpPathId"
                inputmode="numeric"
                :disabled="writing || loggedOut"
                placeholder="0（根目录）"
              />
              <n-button secondary :disabled="writing || loggedOut" @click="openFolderPicker">
                修改
              </n-button>
            </div>
          </div>

          <label v-if="txtSourceName" class="cloud-add-txt-opt">
            <n-checkbox v-model:checked="txtCreateFolder" :disabled="writing || loggedOut">
              用 TXT「{{ txtSourceName }}」在保存目录下新建文件夹
            </n-checkbox>
          </label>

          <template v-if="addMode === 'bt'">
            <section aria-label="添加 BT 种子任务" class="cloud-add-bt">
              <p class="hint">本地 .torrent 会先上传到保存目录</p>
              <label class="cloud-add-label">
                <span>网盘种子文件 ID</span>
                <n-input
                  v-model:value="torrentFileId"
                  inputmode="numeric"
                  :disabled="writing || previewingTorrent || loggedOut"
                  placeholder="云盘中 .torrent 的文件 ID"
                />
              </label>
              <div class="cloud-add-bt-actions">
                <n-button
                  type="primary"
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut || !torrentFileId.trim()"
                  @click="previewBtFromCloud"
                >
                  {{ previewingTorrent ? '正在解析…' : '解析云盘种子' }}
                </n-button>
                <n-button
                  secondary
                  :disabled="writing || previewingTorrent || loggedOut"
                  @click="previewBtFromLocal"
                >
                  选择本地 .torrent
                </n-button>
              </div>
            </section>

            <div v-if="torrentPreview" aria-label="种子文件列表" class="torrent-preview">
              <header class="torrent-preview__head">
                <div>
                  <strong>{{ torrentPreview.torrentName || '未命名种子' }}</strong>
                  <p class="muted">
                    共 {{ torrentPreview.fileCount }} 个文件 ·
                    {{ torrentPreview.fileSize > 0 ? formatBytes(torrentPreview.fileSize) : '—' }}
                    <template v-if="torrentPreviewSource?.kind === 'local'">
                      · 本地已暂存
                    </template>
                  </p>
                </div>
                <div class="form-actions">
                  <n-button secondary size="small" :disabled="writing" @click="clearTorrentPreview">
                    取消
                  </n-button>
                </div>
              </header>
              <p class="hint">
                已选 {{ torrentWantedCount }} 项
                <template v-if="torrentWantedSize > 0">
                  · {{ formatBytes(torrentWantedSize) }}
                </template>
              </p>
              <div class="torrent-preview__toolbar">
                <n-checkbox
                  :checked="torrentAllSelected"
                  :disabled="writing"
                  @update:checked="toggleTorrentSelectAll"
                  class="torrent-preview__all"
                >
                  全选
                </n-checkbox>
              </div>
              <ul class="torrent-file-list">
                <li v-for="file in torrentPreview.files" :key="file.index">
                  <label>
                    <n-checkbox
                      :checked="torrentWanted.has(file.index)"
                      :disabled="writing"
                      @update:checked="() => toggleTorrentFile(file.index)"
                    />
                    <span class="torrent-file-list__name">{{
                      file.path || `文件 #${file.index + 1}`
                    }}</span>
                    <span :class="['muted', 'numeric']">{{
                      file.size > 0 ? formatBytes(file.size) : '—'
                    }}</span>
                  </label>
                </li>
              </ul>
            </div>
          </template>

          <p v-if="writeError" class="error-banner">{{ writeError.message }}</p>
          <p v-if="addResultSummary" class="hint" role="status">{{ addResultSummary }}</p>
          <p v-if="addOutcomes?.some((item) => item.status === 'unconfirmed')" class="hint">
            待核对链接可能已创建，请先核对任务列表。输入框仅保留失败和未提交链接。
          </p>
          <ul v-if="addOutcomes?.length" aria-label="链接添加结果" class="batch-failure-list">
            <li v-for="(outcome, index) in addOutcomes" :key="`${outcome.url}-${index}`">
              <span class="batch-failure-name">{{ addStatusLabels[outcome.status] }}</span>
              <span class="muted">{{ outcome.url || '（未返回链接）' }}</span>
            </li>
          </ul>
          <p v-if="btResult" class="hint">
            已添加「{{ btResult.torrentName || btResult.infoHash }}」（{{ btResult.fileCount }}
            个文件）
          </p>
          <ul
            v-if="torrentLocalOutcomes?.length"
            aria-label="种子添加结果"
            class="batch-failure-list"
          >
            <li v-for="(outcome, index) in torrentLocalOutcomes" :key="`${outcome.path}-${index}`">
              <span class="batch-failure-name">{{ outcome.ok ? '成功' : '失败' }}</span>
              <span class="muted">{{
                outcome.result?.torrentName || outcome.path.split(/[/\\]/).pop() || outcome.path
              }}</span>
              <span v-if="outcome.error" class="muted"> — {{ outcome.error.message }}</span>
            </li>
          </ul>
        </div>

        <footer class="cloud-add-foot">
          <button
            type="button"
            :disabled="writing || previewingTorrent"
            @click="addMode = addMode === 'bt' ? 'urls' : 'bt'"
            :class="['files-link-btn', 'cloud-add-bt-link']"
          >
            {{ addMode === 'bt' ? '收起 BT 种子' : '添加 BT 种子' }}
          </button>
          <span v-if="quotaLabel" class="files-count">{{ quotaLabel }}</span>
          <span v-else-if="quotaError" class="files-count">配额：{{ quotaError.message }}</span>
          <div class="cloud-add-actions">
            <n-button
              v-if="addMode === 'urls'"
              type="primary"
              :disabled="writing || loggedOut || !urlInput.trim()"
              @click="submitUrls"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
            <n-button
              v-else
              type="primary"
              :disabled="writing || loggedOut || torrentWantedCount === 0"
              @click="confirmTorrentAdd"
            >
              {{ writing ? '正在创建…' : '立即创建' }}
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

    <n-modal
      v-model:show="folderPickerOpen"
      :z-index="3000"
      :mask-closable="!folderPickerLoading"
      :close-on-esc="!folderPickerLoading"
      @after-leave="onFolderPickerClosed"
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-label="选择保存目录"
        class="folder-picker-dialog"
      >
        <header class="folder-picker-dialog__head">
          <h2>选择保存目录</h2>
          <button
            type="button"
            :disabled="folderPickerLoading"
            title="关闭"
            aria-label="关闭"
            @click="folderPickerOpen = false"
            class="cloud-add-close"
          >
            <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="m6 6 12 12M18 6 6 18"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
              />
            </svg>
          </button>
        </header>

        <nav aria-label="目录路径" class="folder-picker-dialog__crumbs">
          <template v-for="(item, index) in folderPickerPath" :key="`${item.id}-${index}`">
            <span v-if="index > 0" aria-hidden="true" class="folder-picker-dialog__sep">/</span>
            <button
              type="button"
              :disabled="folderPickerLoading"
              @click="goFolderPickerPath(item)"
              class="files-link-btn"
            >
              {{ item.name || item.id }}
            </button>
          </template>
        </nav>

        <div class="folder-picker-dialog__body">
          <div v-if="folderPickerError" class="folder-picker-dialog__error">
            <p class="error-banner">{{ folderPickerError.message }}</p>
            <div class="folder-picker-dialog__error-actions">
              <n-button size="small" secondary @click="retryFolderPicker">重试</n-button>
              <n-button size="small" secondary @click="goFolderPickerRoot">回到根目录</n-button>
            </div>
          </div>

          <n-spin :show="folderPickerLoading">
            <ul v-if="folderPickerDirs.length" class="folder-picker-dialog__list">
              <li v-for="dir in folderPickerDirs" :key="dir.id">
                <button
                  type="button"
                  :disabled="folderPickerLoading"
                  @click="enterFolderPickerDir(dir)"
                  class="folder-picker-dialog__item"
                >
                  <svg
                    viewBox="0 0 24 24"
                    fill="none"
                    aria-hidden="true"
                    class="folder-picker-dialog__icon"
                  >
                    <path
                      d="M3 7.2A1.7 1.7 0 0 1 4.7 5.5h4l2 2.2h8.6A1.7 1.7 0 0 1 21 9.4v8a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 17.4V7.2Z"
                      stroke="currentColor"
                      stroke-width="1.6"
                      stroke-linejoin="round"
                    />
                  </svg>
                  <span>{{ dir.name }}</span>
                </button>
              </li>
            </ul>
            <p
              v-else-if="!folderPickerLoading && !folderPickerError"
              :class="['folder-picker-dialog__empty', 'muted']"
            >
              {{ folderPickerHasMore ? '当前页没有子文件夹，可继续加载' : '此目录下没有子文件夹' }}
            </p>
          </n-spin>

          <div v-if="folderPickerHasMore && !folderPickerError" class="folder-picker-dialog__more">
            <n-button
              size="small"
              secondary
              :disabled="folderPickerLoading"
              @click="loadMoreFolderPicker"
            >
              {{ folderPickerLoading ? '加载中…' : '加载更多' }}
            </n-button>
          </div>
        </div>

        <footer class="folder-picker-dialog__foot">
          <span class="muted">当前：{{ folderPickerCurrentName }}</span>
          <div class="folder-picker-dialog__actions">
            <n-button secondary @click="folderPickerOpen = false">取消</n-button>
            <n-button
              type="primary"
              :disabled="folderPickerLoading || !!folderPickerError"
              @click="confirmFolderPicker"
            >
              使用此目录
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

    <n-modal v-model:show="filterModalOpen" :mask-closable="!loading" :close-on-esc="!loading">
      <section role="dialog" aria-modal="true" aria-label="筛选任务" class="cloud-add-modal">
        <header class="cloud-add-head">
          <h2>筛选任务</h2>
        </header>
        <div class="cloud-add-body">
          <label class="cloud-add-label">
            <span>筛选类型</span>
            <n-radio-group v-model:value="filterType">
              <n-radio value="name">名称</n-radio>
              <n-radio value="regex">名称正则</n-radio>
              <n-radio value="hash">哈希</n-radio>
              <n-radio value="url">链接</n-radio>
            </n-radio-group>
          </label>
          <label class="cloud-add-label">
            <span>关键词</span>
            <n-input
              v-model:value="filterKeyword"
              :disabled="loading || loggedOut"
              placeholder="名称、正则、哈希或链接"
            />
          </label>
          <label class="cloud-add-label">
            <span>任务状态</span>
            <n-select
              v-model:value="filterStatus"
              :options="filterStatusOptions"
              :disabled="loading || loggedOut"
            />
          </label>
          <label class="cloud-add-label">
            <span>扫描前 N 页</span>
            <n-input-number
              v-model:value="filterMaxPages"
              :min="1"
              :max="20"
              :step="1"
              :disabled="loading || loggedOut"
            />
          </label>
          <p v-if="filterError" class="error-banner">{{ filterError.message }}</p>
        </div>
        <footer class="cloud-add-foot">
          <n-button secondary :disabled="loading" @click="resetFilterForm">重置</n-button>
          <div class="cloud-add-actions">
            <n-button secondary :disabled="loading" @click="filterModalOpen = false">取消</n-button>
            <n-button type="primary" :disabled="loading || loggedOut" @click="submitFilter">
              {{ loading ? '正在查找…' : '查找' }}
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

    <n-modal v-model:show="exportModalOpen" :mask-closable="!exporting" :close-on-esc="!exporting">
      <section role="dialog" aria-modal="true" aria-label="导出链接" class="cloud-add-modal">
        <header class="cloud-add-head">
          <h2>导出链接</h2>
        </header>
        <div class="cloud-add-body">
          <label class="cloud-add-label">
            <span>导出范围</span>
            <n-radio-group v-model:value="exportScope" :disabled="exporting">
              <n-radio value="unfinished">导出未完成</n-radio>
              <n-radio value="finished">导出已完成</n-radio>
              <n-radio value="all">导出全部</n-radio>
            </n-radio-group>
          </label>
        </div>
        <footer class="cloud-add-foot">
          <div class="cloud-add-actions">
            <n-button secondary :disabled="exporting" @click="exportModalOpen = false">
              取消
            </n-button>
            <n-button type="primary" :disabled="exporting || loggedOut" @click="submitExportLinks">
              {{ exporting ? '正在导出…' : '立即导出' }}
            </n-button>
          </div>
        </footer>
      </section>
    </n-modal>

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

<style lang="less" scoped>
@import './cloud.less';
</style>
